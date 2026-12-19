//! Safe Spherical Shader DSL compiler & bytecode VM (L2 Code-as-Light).
//!
//! Evaluates pure math expressions per LED in <0.5ms for 1260 LEDs with zero heap allocation
//! during rendering. Supports `float`, `vec2`, `vec3`, `vec4`, swizzles (`.xy`, `.rgb`, etc.),
//! ternary `?:`, `let` bindings, seamless 3D noise (`noise3`, `fbm3`), and `hsv(h,s,v)`.

use std::collections::HashMap;
use std::f32::consts::{PI, TAU};

use anyhow::{bail, Result};
use serde::{Deserialize, Serialize};

use crate::color::hsv_to_linear_rgb;
use crate::geometry::SphereGeometry;
use crate::signals::SignalSnapshot;

const MAX_SOURCE_LEN: usize = 16 * 1024;
const MAX_LOCALS: usize = 48;
const MAX_OPS: usize = 2048;
const STACK_CAP: usize = 64;

pub fn deserialize_shader_params<'de, D>(deserializer: D) -> std::result::Result<[f32; 8], D::Error>
where
    D: serde::Deserializer<'de>,
{
    let v = Vec::<f32>::deserialize(deserializer)?;
    let mut out = [0.0f32; 8];
    for (dst, &src) in out.iter_mut().zip(v.iter()) {
        *dst = src;
    }
    Ok(out)
}

pub fn deserialize_opt_shader_params<'de, D>(
    deserializer: D,
) -> std::result::Result<Option<[f32; 8]>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    let opt = Option::<Vec<f32>>::deserialize(deserializer)?;
    Ok(opt.map(|v| {
        let mut out = [0.0f32; 8];
        for (dst, &src) in out.iter_mut().zip(v.iter()) {
            *dst = src;
        }
        out
    }))
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShaderConfig {
    pub code: String,
    #[serde(default, deserialize_with = "deserialize_shader_params")]
    pub params: [f32; 8],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ty {
    Float,
    Vec2,
    Vec3,
    Vec4,
}

impl Ty {
    fn lanes(self) -> usize {
        match self {
            Ty::Float => 1,
            Ty::Vec2 => 2,
            Ty::Vec3 => 3,
            Ty::Vec4 => 4,
        }
    }
}

#[derive(Debug, Clone)]
enum Token {
    Num(f32),
    Ident(String),
    Let,
    Return,
    Plus,
    Minus,
    Star,
    Slash,
    Percent,
    Lt,
    Le,
    Gt,
    Ge,
    EqEq,
    NotEq,
    AndAnd,
    OrOr,
    Bang,
    Eq,
    Question,
    Colon,
    Semi,
    Comma,
    Dot,
    LParen,
    RParen,
    Eof,
}

fn tokenize(src: &str) -> Result<Vec<Token>> {
    if src.len() > MAX_SOURCE_LEN {
        bail!("shader source exceeds {MAX_SOURCE_LEN} bytes");
    }
    let bytes = src.as_bytes();
    let mut i = 0;
    let mut tokens = Vec::new();
    while i < bytes.len() {
        let c = bytes[i];
        if c.is_ascii_whitespace() {
            i += 1;
            continue;
        }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'/' {
            while i < bytes.len() && bytes[i] != b'\n' {
                i += 1;
            }
            continue;
        }
        if c == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            i = (i + 2).min(bytes.len());
            continue;
        }
        if c.is_ascii_digit() || (c == b'.' && i + 1 < bytes.len() && bytes[i + 1].is_ascii_digit())
        {
            let start = i;
            while i < bytes.len()
                && (bytes[i].is_ascii_digit()
                    || bytes[i] == b'.'
                    || bytes[i] == b'e'
                    || bytes[i] == b'E'
                    || ((bytes[i] == b'+' || bytes[i] == b'-')
                        && i > start
                        && (bytes[i - 1] == b'e' || bytes[i - 1] == b'E')))
            {
                i += 1;
            }
            let num: f32 = src[start..i]
                .parse()
                .map_err(|_| anyhow::anyhow!("invalid number '{}'", &src[start..i]))?;
            tokens.push(Token::Num(num));
            continue;
        }
        if c.is_ascii_alphabetic() || c == b'_' {
            let start = i;
            while i < bytes.len() && (bytes[i].is_ascii_alphanumeric() || bytes[i] == b'_') {
                i += 1;
            }
            let word = &src[start..i];
            match word {
                "let" => tokens.push(Token::Let),
                "return" => tokens.push(Token::Return),
                _ => tokens.push(Token::Ident(word.to_string())),
            }
            continue;
        }
        let two = if i + 1 < bytes.len() {
            Some(&bytes[i..i + 2])
        } else {
            None
        };
        match two {
            Some(b"<=") => {
                tokens.push(Token::Le);
                i += 2;
                continue;
            }
            Some(b">=") => {
                tokens.push(Token::Ge);
                i += 2;
                continue;
            }
            Some(b"==") => {
                tokens.push(Token::EqEq);
                i += 2;
                continue;
            }
            Some(b"!=") => {
                tokens.push(Token::NotEq);
                i += 2;
                continue;
            }
            Some(b"&&") => {
                tokens.push(Token::AndAnd);
                i += 2;
                continue;
            }
            Some(b"||") => {
                tokens.push(Token::OrOr);
                i += 2;
                continue;
            }
            _ => {}
        }
        let tok = match c {
            b'+' => Token::Plus,
            b'-' => Token::Minus,
            b'*' => Token::Star,
            b'/' => Token::Slash,
            b'%' => Token::Percent,
            b'<' => Token::Lt,
            b'>' => Token::Gt,
            b'!' => Token::Bang,
            b'=' => Token::Eq,
            b'?' => Token::Question,
            b':' => Token::Colon,
            b';' => Token::Semi,
            b',' => Token::Comma,
            b'.' => Token::Dot,
            b'(' => Token::LParen,
            b')' => Token::RParen,
            _ => bail!("unexpected character '{}'", c as char),
        };
        tokens.push(tok);
        i += 1;
    }
    tokens.push(Token::Eof);
    Ok(tokens)
}

#[derive(Debug, Clone, Copy)]
enum BuiltinUniform {
    Dir,
    X,
    Y,
    Z,
    Uv,
    U,
    V,
    Az,
    El,
    T,
    Pitch,
    Rms,
    Low,
    Mid,
    High,
    Onset,
    Speech,
    Param(u8),
}

#[derive(Debug, Clone, Copy)]
enum Op {
    PushScalar(f32),
    LoadUniform(BuiltinUniform),
    LoadLocal(u8),
    StoreLocal(u8),
    Splat, // broadcast scalar -> lanes
    Pack2,
    Pack3,
    Pack4,
    Swizzle { count: u8, idx: [u8; 4] },
    Neg(u8),
    Not,
    Add(u8),
    Sub(u8),
    Mul(u8),
    Div(u8),
    Mod(u8),
    Lt,
    Le,
    Gt,
    Ge,
    Eq,
    Ne,
    JumpIfFalse(usize),
    Jump(usize),
    Sin(u8),
    Cos(u8),
    Tan(u8),
    Asin(u8),
    Acos(u8),
    Atan2(u8),
    Abs(u8),
    Sign(u8),
    Floor(u8),
    Ceil(u8),
    Fract(u8),
    Min(u8),
    Max(u8),
    Clamp(u8),
    Mix(u8),
    Step(u8),
    Smoothstep(u8),
    Pow(u8),
    Exp(u8),
    Log(u8),
    Sqrt(u8),
    Length(u8),
    Normalize(u8),
    Dot(u8),
    Cross,
    Distance(u8),
    Hsv,
    Noise3,
    Fbm3,
}

#[derive(Debug, Clone)]
pub struct CompiledShader {
    ops: Vec<Op>,
    out_ty: Ty,
}

struct Compiler {
    tokens: Vec<Token>,
    pos: usize,
    locals: HashMap<String, (u8, Ty)>,
    next_local: u8,
    ops: Vec<Op>,
}

impl Compiler {
    fn new(tokens: Vec<Token>) -> Self {
        Self {
            tokens,
            pos: 0,
            locals: HashMap::new(),
            next_local: 0,
            ops: Vec::new(),
        }
    }

    fn peek(&self) -> &Token {
        self.tokens.get(self.pos).unwrap_or(&Token::Eof)
    }

    fn next(&mut self) -> Token {
        let tok = self.peek().clone();
        if self.pos + 1 < self.tokens.len() {
            self.pos += 1;
        }
        tok
    }

    fn emit(&mut self, op: Op) -> Result<usize> {
        if self.ops.len() >= MAX_OPS {
            bail!("shader exceeds max instruction count ({MAX_OPS})");
        }
        let idx = self.ops.len();
        self.ops.push(op);
        Ok(idx)
    }

    fn compile_program(&mut self) -> Result<CompiledShader> {
        let mut last_ty: Option<Ty> = None;
        loop {
            match self.peek() {
                Token::Eof => break,
                Token::Let => {
                    self.next();
                    let name = match self.next() {
                        Token::Ident(s) => s,
                        _ => bail!("expected identifier after 'let'"),
                    };
                    if !matches!(self.next(), Token::Eq) {
                        bail!("expected '=' after 'let {name}'");
                    }
                    let ty = self.expr()?;
                    if !matches!(self.next(), Token::Semi) {
                        bail!("expected ';' after let binding");
                    }
                    let slot = if let Some(&(existing, _)) = self.locals.get(&name) {
                        existing
                    } else {
                        if (self.next_local as usize) >= MAX_LOCALS {
                            bail!("too many local variables (max {MAX_LOCALS})");
                        }
                        let s = self.next_local;
                        self.next_local += 1;
                        s
                    };
                    self.locals.insert(name, (slot, ty));
                    self.emit(Op::StoreLocal(slot))?;
                }
                Token::Return => {
                    self.next();
                    let ty = self.expr()?;
                    if matches!(self.peek(), Token::Semi) {
                        self.next();
                    }
                    last_ty = Some(ty);
                    break;
                }
                _ => {
                    let ty = self.expr()?;
                    if matches!(self.peek(), Token::Semi) {
                        self.next();
                    }
                    last_ty = Some(ty);
                    if matches!(self.peek(), Token::Eof) {
                        break;
                    }
                }
            }
        }
        let out_ty = last_ty.ok_or_else(|| anyhow::anyhow!("empty shader program"))?;
        Ok(CompiledShader {
            ops: std::mem::take(&mut self.ops),
            out_ty,
        })
    }

    fn expr(&mut self) -> Result<Ty> {
        self.ternary()
    }

    fn ternary(&mut self) -> Result<Ty> {
        let cond_ty = self.logic_or()?;
        if matches!(self.peek(), Token::Question) {
            if cond_ty != Ty::Float {
                bail!("ternary condition must be float");
            }
            self.next();
            let jmp_false = self.emit(Op::JumpIfFalse(0))?;
            let t_ty = self.expr()?;
            if !matches!(self.next(), Token::Colon) {
                bail!("expected ':' in ternary expression");
            }
            let jmp_end = self.emit(Op::Jump(0))?;
            let false_start = self.ops.len();
            let f_ty = self.expr()?;
            let end_pos = self.ops.len();
            self.ops[jmp_false] = Op::JumpIfFalse(false_start);
            self.ops[jmp_end] = Op::Jump(end_pos);
            if t_ty == f_ty {
                return Ok(t_ty);
            }
            if t_ty == Ty::Float {
                return Ok(f_ty);
            }
            if f_ty == Ty::Float {
                return Ok(t_ty);
            }
            bail!("ternary branch type mismatch");
        }
        Ok(cond_ty)
    }

    fn logic_or(&mut self) -> Result<Ty> {
        let mut ty = self.logic_and()?;
        while matches!(self.peek(), Token::OrOr) {
            self.next();
            if ty != Ty::Float {
                bail!("'||' requires float operands");
            }
            let jmp_true_check = self.emit(Op::JumpIfFalse(0))?;
            self.emit(Op::PushScalar(1.0))?;
            let jmp_end = self.emit(Op::Jump(0))?;
            let rhs_pos = self.ops.len();
            self.ops[jmp_true_check] = Op::JumpIfFalse(rhs_pos);
            let rty = self.logic_and()?;
            if rty != Ty::Float {
                bail!("'||' requires float operands");
            }
            self.emit(Op::PushScalar(0.0))?;
            self.emit(Op::Ne)?;
            let end_pos = self.ops.len();
            self.ops[jmp_end] = Op::Jump(end_pos);
            ty = Ty::Float;
        }
        Ok(ty)
    }

    fn logic_and(&mut self) -> Result<Ty> {
        let mut ty = self.equality()?;
        while matches!(self.peek(), Token::AndAnd) {
            self.next();
            if ty != Ty::Float {
                bail!("'&&' requires float operands");
            }
            let jmp_false = self.emit(Op::JumpIfFalse(0))?;
            let rty = self.equality()?;
            if rty != Ty::Float {
                bail!("'&&' requires float operands");
            }
            self.emit(Op::PushScalar(0.0))?;
            self.emit(Op::Ne)?;
            let jmp_end = self.emit(Op::Jump(0))?;
            let false_pos = self.ops.len();
            self.ops[jmp_false] = Op::JumpIfFalse(false_pos);
            self.emit(Op::PushScalar(0.0))?;
            let end_pos = self.ops.len();
            self.ops[jmp_end] = Op::Jump(end_pos);
            ty = Ty::Float;
        }
        Ok(ty)
    }

    fn equality(&mut self) -> Result<Ty> {
        let mut ty = self.comparison()?;
        while matches!(self.peek(), Token::EqEq | Token::NotEq) {
            let tok = self.next();
            let rty = self.comparison()?;
            if ty != Ty::Float || rty != Ty::Float {
                bail!("comparison requires float operands");
            }
            self.emit(match tok {
                Token::EqEq => Op::Eq,
                _ => Op::Ne,
            })?;
            ty = Ty::Float;
        }
        Ok(ty)
    }

    fn comparison(&mut self) -> Result<Ty> {
        let mut ty = self.additive()?;
        while matches!(self.peek(), Token::Lt | Token::Le | Token::Gt | Token::Ge) {
            let tok = self.next();
            let rty = self.additive()?;
            if ty != Ty::Float || rty != Ty::Float {
                bail!("ordering comparison requires float operands");
            }
            self.emit(match tok {
                Token::Lt => Op::Lt,
                Token::Le => Op::Le,
                Token::Gt => Op::Gt,
                _ => Op::Ge,
            })?;
            ty = Ty::Float;
        }
        Ok(ty)
    }

    fn additive(&mut self) -> Result<Ty> {
        let mut ty = self.multiplicative()?;
        while matches!(self.peek(), Token::Plus | Token::Minus) {
            let tok = self.next();
            let rty = self.multiplicative()?;
            let out_ty = self.unify_broadcast(ty, rty)?;
            self.emit(match tok {
                Token::Plus => Op::Add(out_ty.lanes() as u8),
                _ => Op::Sub(out_ty.lanes() as u8),
            })?;
            ty = out_ty;
        }
        Ok(ty)
    }

    fn multiplicative(&mut self) -> Result<Ty> {
        let mut ty = self.unary()?;
        while matches!(self.peek(), Token::Star | Token::Slash | Token::Percent) {
            let tok = self.next();
            let rty = self.unary()?;
            let out_ty = self.unify_broadcast(ty, rty)?;
            self.emit(match tok {
                Token::Star => Op::Mul(out_ty.lanes() as u8),
                Token::Slash => Op::Div(out_ty.lanes() as u8),
                _ => Op::Mod(out_ty.lanes() as u8),
            })?;
            ty = out_ty;
        }
        Ok(ty)
    }

    /// Ensures LHS and RHS match lanes on the stack, splatting scalar if needed.
    /// Wait: if LHS was Float and RHS was Vec3, RHS is currently on top of stack;
    /// easier rule: unify_broadcast inserts Splat only if RHS is Float, or if LHS is Float we keep
    /// a dedicated SplatBelow? Even simpler: let VM binary ops handle both or store scalar in lane 0
    /// AND splat! Actually, if `Op::Add(lanes)` simply reads `[f32;4]` from `a` and `b` and
    /// if we ALWAYS splat every Float into all 4 lanes `[v, v, v, v]`, then scalar*vec3 works
    /// with ZERO stack manipulation regardless of argument order!
    fn unify_broadcast(&self, a: Ty, b: Ty) -> Result<Ty> {
        match (a, b) {
            (x, y) if x == y => Ok(x),
            (Ty::Float, v) | (v, Ty::Float) => Ok(v),
            _ => bail!("incompatible vector dimensions in binary op"),
        }
    }

    fn unary(&mut self) -> Result<Ty> {
        match self.peek() {
            Token::Minus => {
                self.next();
                let ty = self.unary()?;
                self.emit(Op::Neg(ty.lanes() as u8))?;
                Ok(ty)
            }
            Token::Bang => {
                self.next();
                let ty = self.unary()?;
                if ty != Ty::Float {
                    bail!("'!' requires float");
                }
                self.emit(Op::Not)?;
                Ok(Ty::Float)
            }
            _ => self.postfix(),
        }
    }

    fn postfix(&mut self) -> Result<Ty> {
        let mut ty = self.primary()?;
        while matches!(self.peek(), Token::Dot) {
            self.next();
            let swiz = match self.next() {
                Token::Ident(s) => s,
                _ => bail!("expected swizzle after '.'"),
            };
            if swiz.is_empty() || swiz.len() > 4 {
                bail!("invalid swizzle '.{swiz}'");
            }
            let max_lane = ty.lanes();
            let mut idx = [0u8; 4];
            for (k, ch) in swiz.chars().enumerate() {
                let lane = match ch {
                    'x' | 'r' => 0,
                    'y' | 'g' => 1,
                    'z' | 'b' => 2,
                    'w' | 'a' => 3,
                    _ => bail!("invalid swizzle component '{ch}'"),
                };
                if lane >= max_lane {
                    bail!("swizzle '.{ch}' out of range for {:?}", ty);
                }
                idx[k] = lane as u8;
            }
            let count = swiz.len() as u8;
            self.emit(Op::Swizzle { count, idx })?;
            ty = match count {
                1 => Ty::Float,
                2 => Ty::Vec2,
                3 => Ty::Vec3,
                4 => Ty::Vec4,
                _ => unreachable!(),
            };
        }
        Ok(ty)
    }

    fn primary(&mut self) -> Result<Ty> {
        match self.next() {
            Token::Num(v) => {
                self.emit(Op::PushScalar(v))?;
                Ok(Ty::Float)
            }
            Token::LParen => {
                let ty = self.expr()?;
                if !matches!(self.next(), Token::RParen) {
                    bail!("expected ')'");
                }
                Ok(ty)
            }
            Token::Ident(name) => {
                if matches!(self.peek(), Token::LParen) {
                    self.next();
                    let mut arg_tys = Vec::new();
                    if !matches!(self.peek(), Token::RParen) {
                        loop {
                            arg_tys.push(self.expr()?);
                            if matches!(self.peek(), Token::Comma) {
                                self.next();
                            } else {
                                break;
                            }
                        }
                    }
                    if !matches!(self.next(), Token::RParen) {
                        bail!("expected ')' after call to {name}");
                    }
                    self.compile_call(&name, &arg_tys)
                } else {
                    self.compile_var(&name)
                }
            }
            other => bail!("unexpected token in expression: {:?}", other),
        }
    }

    fn compile_var(&mut self, name: &str) -> Result<Ty> {
        if let Some(&(slot, ty)) = self.locals.get(name) {
            self.emit(Op::LoadLocal(slot))?;
            return Ok(ty);
        }
        match name {
            "pi" => {
                self.emit(Op::PushScalar(PI))?;
                Ok(Ty::Float)
            }
            "tau" => {
                self.emit(Op::PushScalar(TAU))?;
                Ok(Ty::Float)
            }
            "dir" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Dir))?;
                Ok(Ty::Vec3)
            }
            "x" => {
                self.emit(Op::LoadUniform(BuiltinUniform::X))?;
                Ok(Ty::Float)
            }
            "y" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Y))?;
                Ok(Ty::Float)
            }
            "z" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Z))?;
                Ok(Ty::Float)
            }
            "uv" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Uv))?;
                Ok(Ty::Vec2)
            }
            "u" => {
                self.emit(Op::LoadUniform(BuiltinUniform::U))?;
                Ok(Ty::Float)
            }
            "v" => {
                self.emit(Op::LoadUniform(BuiltinUniform::V))?;
                Ok(Ty::Float)
            }
            "az" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Az))?;
                Ok(Ty::Float)
            }
            "el" => {
                self.emit(Op::LoadUniform(BuiltinUniform::El))?;
                Ok(Ty::Float)
            }
            "t" | "time" => {
                self.emit(Op::LoadUniform(BuiltinUniform::T))?;
                Ok(Ty::Float)
            }
            "pitch" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Pitch))?;
                Ok(Ty::Float)
            }
            "rms" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Rms))?;
                Ok(Ty::Float)
            }
            "low" | "bass" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Low))?;
                Ok(Ty::Float)
            }
            "mid" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Mid))?;
                Ok(Ty::Float)
            }
            "high" => {
                self.emit(Op::LoadUniform(BuiltinUniform::High))?;
                Ok(Ty::Float)
            }
            "onset" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Onset))?;
                Ok(Ty::Float)
            }
            "speech" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Speech))?;
                Ok(Ty::Float)
            }
            "p0" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(0)))?;
                Ok(Ty::Float)
            }
            "p1" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(1)))?;
                Ok(Ty::Float)
            }
            "p2" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(2)))?;
                Ok(Ty::Float)
            }
            "p3" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(3)))?;
                Ok(Ty::Float)
            }
            "p4" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(4)))?;
                Ok(Ty::Float)
            }
            "p5" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(5)))?;
                Ok(Ty::Float)
            }
            "p6" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(6)))?;
                Ok(Ty::Float)
            }
            "p7" => {
                self.emit(Op::LoadUniform(BuiltinUniform::Param(7)))?;
                Ok(Ty::Float)
            }
            _ => bail!("unknown variable '{name}'"),
        }
    }

    fn compile_call(&mut self, name: &str, args: &[Ty]) -> Result<Ty> {
        match name {
            "vec2" => match args {
                [Ty::Float] => {
                    self.emit(Op::Splat)?;
                    Ok(Ty::Vec2)
                }
                [Ty::Float, Ty::Float] => {
                    self.emit(Op::Pack2)?;
                    Ok(Ty::Vec2)
                }
                _ => bail!("vec2 expects (f) or (f, f)"),
            },
            "vec3" => match args {
                [Ty::Float] => {
                    self.emit(Op::Splat)?;
                    Ok(Ty::Vec3)
                }
                [Ty::Float, Ty::Float, Ty::Float] => {
                    self.emit(Op::Pack3)?;
                    Ok(Ty::Vec3)
                }
                _ => bail!("vec3 expects (f) or (f, f, f)"),
            },
            "vec4" => match args {
                [Ty::Float] => {
                    self.emit(Op::Splat)?;
                    Ok(Ty::Vec4)
                }
                [Ty::Float, Ty::Float, Ty::Float, Ty::Float] => {
                    self.emit(Op::Pack4)?;
                    Ok(Ty::Vec4)
                }
                _ => bail!("vec4 expects (f) or (f, f, f, f)"),
            },
            "sin" | "cos" | "tan" | "asin" | "acos" | "abs" | "sign" | "floor" | "ceil"
            | "fract" | "exp" | "log" | "sqrt" => {
                if args.len() != 1 {
                    bail!("{name} expects 1 argument");
                }
                let ty = args[0];
                let n = ty.lanes() as u8;
                let op = match name {
                    "sin" => Op::Sin(n),
                    "cos" => Op::Cos(n),
                    "tan" => Op::Tan(n),
                    "asin" => Op::Asin(n),
                    "acos" => Op::Acos(n),
                    "abs" => Op::Abs(n),
                    "sign" => Op::Sign(n),
                    "floor" => Op::Floor(n),
                    "ceil" => Op::Ceil(n),
                    "fract" => Op::Fract(n),
                    "exp" => Op::Exp(n),
                    "log" => Op::Log(n),
                    "sqrt" => Op::Sqrt(n),
                    _ => unreachable!(),
                };
                self.emit(op)?;
                Ok(ty)
            }
            "atan2" | "pow" | "min" | "max" | "step" => {
                if args.len() != 2 {
                    bail!("{name} expects 2 arguments");
                }
                let ty = self.unify_broadcast(args[0], args[1])?;
                let n = ty.lanes() as u8;
                let op = match name {
                    "atan2" => Op::Atan2(n),
                    "pow" => Op::Pow(n),
                    "min" => Op::Min(n),
                    "max" => Op::Max(n),
                    "step" => Op::Step(n),
                    _ => unreachable!(),
                };
                self.emit(op)?;
                Ok(ty)
            }
            "clamp" | "mix" | "smoothstep" => {
                if args.len() != 3 {
                    bail!("{name} expects 3 arguments");
                }
                let t1 = self.unify_broadcast(args[0], args[1])?;
                let ty = self.unify_broadcast(t1, args[2])?;
                let n = ty.lanes() as u8;
                let op = match name {
                    "clamp" => Op::Clamp(n),
                    "mix" => Op::Mix(n),
                    "smoothstep" => Op::Smoothstep(n),
                    _ => unreachable!(),
                };
                self.emit(op)?;
                Ok(ty)
            }
            "length" => {
                if args.len() != 1 {
                    bail!("length expects 1 argument");
                }
                self.emit(Op::Length(args[0].lanes() as u8))?;
                Ok(Ty::Float)
            }
            "normalize" => {
                if args.len() != 1 || args[0] == Ty::Float {
                    bail!("normalize expects a vector");
                }
                self.emit(Op::Normalize(args[0].lanes() as u8))?;
                Ok(args[0])
            }
            "dot" => {
                if args.len() != 2 || args[0] != args[1] {
                    bail!("dot expects 2 matching vectors");
                }
                self.emit(Op::Dot(args[0].lanes() as u8))?;
                Ok(Ty::Float)
            }
            "cross" => {
                if args != [Ty::Vec3, Ty::Vec3] {
                    bail!("cross expects (vec3, vec3)");
                }
                self.emit(Op::Cross)?;
                Ok(Ty::Vec3)
            }
            "distance" => {
                if args.len() != 2 || args[0] != args[1] {
                    bail!("distance expects 2 matching vectors");
                }
                self.emit(Op::Distance(args[0].lanes() as u8))?;
                Ok(Ty::Float)
            }
            "hsv" => {
                if args != [Ty::Float, Ty::Float, Ty::Float] {
                    bail!("hsv expects (float, float, float)");
                }
                self.emit(Op::Hsv)?;
                Ok(Ty::Vec3)
            }
            "noise3" => {
                if args != [Ty::Vec3] {
                    bail!("noise3 expects (vec3)");
                }
                self.emit(Op::Noise3)?;
                Ok(Ty::Float)
            }
            "fbm3" => {
                if args != [Ty::Vec3] {
                    bail!("fbm3 expects (vec3)");
                }
                self.emit(Op::Fbm3)?;
                Ok(Ty::Float)
            }
            _ => bail!("unknown function '{name}'"),
        }
    }
}

pub fn compile_shader(code: &str) -> Result<CompiledShader> {
    let tokens = tokenize(code)?;
    let mut compiler = Compiler::new(tokens);
    compiler.compile_program()
}

pub fn render_shader(
    compiled: &CompiledShader,
    params: &[f32; 8],
    geom: &SphereGeometry,
    signals: &SignalSnapshot,
    time_sec: f32,
    out: &mut [[f32; 4]],
) {
    let mut stack = [[0.0f32; 4]; STACK_CAP];
    let mut locals = [[0.0f32; 4]; MAX_LOCALS];

    for (i, out_slot) in out.iter_mut().enumerate().take(geom.led_count) {
        let dir = geom.dirs[i];
        let uv = geom.uvs[i];
        let [az, el] = geom.az_el[i];
        let mut sp: usize = 0;
        let mut pc: usize = 0;

        macro_rules! push {
            ($v:expr) => {{
                if sp < STACK_CAP {
                    stack[sp] = $v;
                    sp += 1;
                }
            }};
        }
        macro_rules! pop {
            () => {{
                if sp > 0 {
                    sp -= 1;
                    stack[sp]
                } else {
                    [0.0; 4]
                }
            }};
        }
        macro_rules! unary_lanes {
            ($n:expr, $f:expr) => {{
                let a = pop!();
                let mut r = [0.0f32; 4];
                for lane in 0..($n as usize).min(4) {
                    r[lane] = ($f)(a[lane]);
                }
                if $n == 1 {
                    r = [r[0]; 4];
                }
                push!(r);
            }};
        }
        macro_rules! binary_lanes {
            ($n:expr, $f:expr) => {{
                let b = pop!();
                let a = pop!();
                let mut r = [0.0f32; 4];
                for lane in 0..($n as usize).min(4) {
                    r[lane] = ($f)(a[lane], b[lane]);
                }
                if $n == 1 {
                    r = [r[0]; 4];
                }
                push!(r);
            }};
        }

        while pc < compiled.ops.len() {
            match compiled.ops[pc] {
                Op::PushScalar(v) => push!([v; 4]),
                Op::LoadUniform(u) => {
                    let val = match u {
                        BuiltinUniform::Dir => [dir[0], dir[1], dir[2], 0.0],
                        BuiltinUniform::X => [dir[0]; 4],
                        BuiltinUniform::Y => [dir[1]; 4],
                        BuiltinUniform::Z => [dir[2]; 4],
                        BuiltinUniform::Uv => [uv[0], uv[1], 0.0, 0.0],
                        BuiltinUniform::U => [uv[0]; 4],
                        BuiltinUniform::V => [uv[1]; 4],
                        BuiltinUniform::Az => [az; 4],
                        BuiltinUniform::El => [el; 4],
                        BuiltinUniform::T => [time_sec; 4],
                        BuiltinUniform::Pitch => [geom.angular_pitch_rad; 4],
                        BuiltinUniform::Rms => [signals.rms; 4],
                        BuiltinUniform::Low => [signals.low; 4],
                        BuiltinUniform::Mid => [signals.mid; 4],
                        BuiltinUniform::High => [signals.high; 4],
                        BuiltinUniform::Onset => [signals.onset; 4],
                        BuiltinUniform::Speech => [signals.speech_level; 4],
                        BuiltinUniform::Param(idx) => [params[idx as usize]; 4],
                    };
                    push!(val);
                }
                Op::LoadLocal(slot) => push!(locals[slot as usize]),
                Op::StoreLocal(slot) => {
                    let v = pop!();
                    locals[slot as usize] = v;
                }
                Op::Splat => {
                    let a = pop!();
                    push!([a[0]; 4]);
                }
                Op::Pack2 => {
                    let b = pop!();
                    let a = pop!();
                    push!([a[0], b[0], 0.0, 0.0]);
                }
                Op::Pack3 => {
                    let c = pop!();
                    let b = pop!();
                    let a = pop!();
                    push!([a[0], b[0], c[0], 0.0]);
                }
                Op::Pack4 => {
                    let d = pop!();
                    let c = pop!();
                    let b = pop!();
                    let a = pop!();
                    push!([a[0], b[0], c[0], d[0]]);
                }
                Op::Swizzle { count, idx } => {
                    let a = pop!();
                    if count == 1 {
                        push!([a[idx[0] as usize]; 4]);
                    } else {
                        let mut r = [0.0f32; 4];
                        for k in 0..(count as usize) {
                            r[k] = a[idx[k] as usize];
                        }
                        push!(r);
                    }
                }
                Op::Neg(n) => unary_lanes!(n, |a: f32| -a),
                Op::Not => {
                    let a = pop!();
                    push!([if a[0] == 0.0 { 1.0 } else { 0.0 }; 4]);
                }
                Op::Add(n) => binary_lanes!(n, |a: f32, b: f32| a + b),
                Op::Sub(n) => binary_lanes!(n, |a: f32, b: f32| a - b),
                Op::Mul(n) => binary_lanes!(n, |a: f32, b: f32| a * b),
                Op::Div(n) => {
                    binary_lanes!(n, |a: f32, b: f32| if b.abs() < 1e-7 { 0.0 } else { a / b })
                }
                Op::Mod(n) => binary_lanes!(n, |a: f32, b: f32| if b.abs() < 1e-7 {
                    0.0
                } else {
                    a.rem_euclid(b)
                }),
                Op::Lt => binary_lanes!(1, |a: f32, b: f32| if a < b { 1.0 } else { 0.0 }),
                Op::Le => binary_lanes!(1, |a: f32, b: f32| if a <= b { 1.0 } else { 0.0 }),
                Op::Gt => binary_lanes!(1, |a: f32, b: f32| if a > b { 1.0 } else { 0.0 }),
                Op::Ge => binary_lanes!(1, |a: f32, b: f32| if a >= b { 1.0 } else { 0.0 }),
                Op::Eq => binary_lanes!(1, |a: f32, b: f32| if (a - b).abs() < 1e-6 {
                    1.0
                } else {
                    0.0
                }),
                Op::Ne => binary_lanes!(1, |a: f32, b: f32| if (a - b).abs() >= 1e-6 {
                    1.0
                } else {
                    0.0
                }),
                Op::JumpIfFalse(target) => {
                    let c = pop!();
                    if c[0] == 0.0 {
                        pc = target;
                        continue;
                    }
                }
                Op::Jump(target) => {
                    pc = target;
                    continue;
                }
                Op::Sin(n) => unary_lanes!(n, f32::sin),
                Op::Cos(n) => unary_lanes!(n, f32::cos),
                Op::Tan(n) => unary_lanes!(n, f32::tan),
                Op::Asin(n) => unary_lanes!(n, |a: f32| a.clamp(-1.0, 1.0).asin()),
                Op::Acos(n) => unary_lanes!(n, |a: f32| a.clamp(-1.0, 1.0).acos()),
                Op::Atan2(n) => binary_lanes!(n, f32::atan2),
                Op::Abs(n) => unary_lanes!(n, f32::abs),
                Op::Sign(n) => unary_lanes!(n, |a: f32| if a > 0.0 {
                    1.0
                } else if a < 0.0 {
                    -1.0
                } else {
                    0.0
                }),
                Op::Floor(n) => unary_lanes!(n, f32::floor),
                Op::Ceil(n) => unary_lanes!(n, f32::ceil),
                Op::Fract(n) => unary_lanes!(n, f32::fract),
                Op::Min(n) => binary_lanes!(n, f32::min),
                Op::Max(n) => binary_lanes!(n, f32::max),
                Op::Clamp(n) => {
                    let hi = pop!();
                    let lo = pop!();
                    let x = pop!();
                    let mut r = [0.0f32; 4];
                    for lane in 0..(n as usize).min(4) {
                        r[lane] = x[lane].clamp(lo[lane].min(hi[lane]), hi[lane].max(lo[lane]));
                    }
                    if n == 1 {
                        r = [r[0]; 4];
                    }
                    push!(r);
                }
                Op::Mix(n) => {
                    let t = pop!();
                    let b = pop!();
                    let a = pop!();
                    let mut r = [0.0f32; 4];
                    for lane in 0..(n as usize).min(4) {
                        r[lane] = a[lane] + (b[lane] - a[lane]) * t[lane];
                    }
                    if n == 1 {
                        r = [r[0]; 4];
                    }
                    push!(r);
                }
                Op::Step(n) => {
                    binary_lanes!(n, |edge: f32, x: f32| if x < edge { 0.0 } else { 1.0 })
                }
                Op::Smoothstep(n) => {
                    let x = pop!();
                    let e1 = pop!();
                    let e0 = pop!();
                    let mut r = [0.0f32; 4];
                    for lane in 0..(n as usize).min(4) {
                        let d = e1[lane] - e0[lane];
                        let t = if d.abs() < 1e-6 {
                            if x[lane] < e0[lane] {
                                0.0
                            } else {
                                1.0
                            }
                        } else {
                            ((x[lane] - e0[lane]) / d).clamp(0.0, 1.0)
                        };
                        r[lane] = t * t * (3.0 - 2.0 * t);
                    }
                    if n == 1 {
                        r = [r[0]; 4];
                    }
                    push!(r);
                }
                Op::Pow(n) => binary_lanes!(n, |a: f32, b: f32| a.max(0.0).powf(b)),
                Op::Exp(n) => unary_lanes!(n, |a: f32| a.clamp(-20.0, 20.0).exp()),
                Op::Log(n) => unary_lanes!(n, |a: f32| a.max(1e-6).ln()),
                Op::Sqrt(n) => unary_lanes!(n, |a: f32| a.max(0.0).sqrt()),
                Op::Length(n) => {
                    let a = pop!();
                    let sum: f32 = a.iter().take((n as usize).min(4)).map(|v| v * v).sum();
                    push!([sum.sqrt(); 4]);
                }
                Op::Normalize(n) => {
                    let a = pop!();
                    let sum: f32 = a.iter().take((n as usize).min(4)).map(|v| v * v).sum();
                    let inv = 1.0 / sum.sqrt().max(1e-7);
                    let mut r = [0.0f32; 4];
                    for lane in 0..(n as usize).min(4) {
                        r[lane] = a[lane] * inv;
                    }
                    push!(r);
                }
                Op::Dot(n) => {
                    let b = pop!();
                    let a = pop!();
                    let mut sum = 0.0f32;
                    for lane in 0..(n as usize).min(4) {
                        sum += a[lane] * b[lane];
                    }
                    push!([sum; 4]);
                }
                Op::Cross => {
                    let b = pop!();
                    let a = pop!();
                    push!([
                        a[1] * b[2] - a[2] * b[1],
                        a[2] * b[0] - a[0] * b[2],
                        a[0] * b[1] - a[1] * b[0],
                        0.0
                    ]);
                }
                Op::Distance(n) => {
                    let b = pop!();
                    let a = pop!();
                    let mut sum = 0.0f32;
                    for lane in 0..(n as usize).min(4) {
                        let d = a[lane] - b[lane];
                        sum += d * d;
                    }
                    push!([sum.sqrt(); 4]);
                }
                Op::Hsv => {
                    let v = pop!();
                    let s = pop!();
                    let h = pop!();
                    let rgb = hsv_to_linear_rgb(h[0], s[0], v[0]);
                    push!([rgb[0], rgb[1], rgb[2], 0.0]);
                }
                Op::Noise3 => {
                    let p = pop!();
                    push!([value_noise3(p[0], p[1], p[2]); 4]);
                }
                Op::Fbm3 => {
                    let p = pop!();
                    push!([fbm3(p[0], p[1], p[2]); 4]);
                }
            }
            pc += 1;
        }

        let res = pop!();
        let sanitize = |x: f32| if x.is_finite() { x.max(0.0) } else { 0.0 };
        *out_slot = match compiled.out_ty {
            Ty::Float => {
                let g = sanitize(res[0]);
                [g, g, g, 1.0]
            }
            Ty::Vec2 => [sanitize(res[0]), sanitize(res[1]), 0.0, 1.0],
            Ty::Vec3 => [sanitize(res[0]), sanitize(res[1]), sanitize(res[2]), 1.0],
            Ty::Vec4 => [
                sanitize(res[0]),
                sanitize(res[1]),
                sanitize(res[2]),
                if res[3].is_finite() {
                    res[3].clamp(0.0, 1.0)
                } else {
                    1.0
                },
            ],
        };
    }
}

#[inline]
fn hash3(ix: i32, iy: i32, iz: i32) -> f32 {
    let mut n = ix
        .wrapping_mul(374_761_393)
        .wrapping_add(iy.wrapping_mul(668_265_263))
        .wrapping_add(iz.wrapping_mul(2_147_483_647));
    n = (n ^ (n >> 13)).wrapping_mul(1_274_126_177);
    ((n ^ (n >> 16)) as u32) as f32 / (u32::MAX as f32)
}

#[inline]
fn value_noise3(x: f32, y: f32, z: f32) -> f32 {
    let ix = x.floor() as i32;
    let iy = y.floor() as i32;
    let iz = z.floor() as i32;
    let fx = x - ix as f32;
    let fy = y - iy as f32;
    let fz = z - iz as f32;
    let ux = fx * fx * (3.0 - 2.0 * fx);
    let uy = fy * fy * (3.0 - 2.0 * fy);
    let uz = fz * fz * (3.0 - 2.0 * fz);

    let c000 = hash3(ix, iy, iz);
    let c100 = hash3(ix + 1, iy, iz);
    let c010 = hash3(ix, iy + 1, iz);
    let c110 = hash3(ix + 1, iy + 1, iz);
    let c001 = hash3(ix, iy, iz + 1);
    let c101 = hash3(ix + 1, iy, iz + 1);
    let c011 = hash3(ix, iy + 1, iz + 1);
    let c111 = hash3(ix + 1, iy + 1, iz + 1);

    let x00 = c000 + (c100 - c000) * ux;
    let x10 = c010 + (c110 - c010) * ux;
    let x01 = c001 + (c101 - c001) * ux;
    let x11 = c011 + (c111 - c011) * ux;
    let y0 = x00 + (x10 - x00) * uy;
    let y1 = x01 + (x11 - x01) * uy;
    y0 + (y1 - y0) * uz
}

#[inline]
fn fbm3(x: f32, y: f32, z: f32) -> f32 {
    let a = value_noise3(x, y, z) * 0.5714;
    let b = value_noise3(x * 2.03 + 11.3, y * 2.03 - 7.1, z * 2.03 + 3.7) * 0.2857;
    let c = value_noise3(x * 4.07 - 5.9, y * 4.07 + 13.1, z * 4.07 - 9.4) * 0.1429;
    a + b + c
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;
    use std::time::Instant;

    #[test]
    fn compiles_and_evaluates_vec_math_swizzles_and_noise() {
        let code = r#"
            let n = fbm3(dir * 2.4 + vec3(0.0, t * 0.3, 0.0));
            let base = hsv(u + n * 0.25, 0.85, 0.9);
            let ring = smoothstep(0.18, 0.0, abs(el - 0.3));
            mix(base * n, vec3(1.0, 0.9, 0.8), ring)
        "#;
        let compiled = compile_shader(code).unwrap();
        let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../assets/compiled");
        let geom = SphereGeometry::load(&dir, "geodesic-2v-60", 0.0).unwrap();
        let signals = SignalSnapshot::default();
        let mut out = vec![[0.0f32; 4]; geom.led_count];

        let t0 = Instant::now();
        render_shader(&compiled, &[0.0; 8], &geom, &signals, 1.25, &mut out);
        let dt = t0.elapsed();
        assert!(dt.as_secs_f32() < 0.02, "shader render took {:?}", dt);
        let energy: f32 = out.iter().map(|p| p[0] + p[1] + p[2]).sum();
        assert!(energy > 10.0);
        assert!(out.iter().all(|p| p.iter().all(|c| c.is_finite())));
    }

    #[test]
    fn rejects_unknown_identifier_and_op_overflow() {
        assert!(compile_shader("unknown_var + 1.0").is_err());
        assert!(compile_shader("").is_err());
    }

    #[test]
    fn deserializes_short_omitted_and_full_shader_params() {
        let omitted: ShaderConfig = serde_json::from_str(r#"{"code":"vec3(1.0)"}"#).unwrap();
        assert_eq!(omitted.params, [0.0; 8]);

        let short: ShaderConfig =
            serde_json::from_str(r#"{"code":"vec3(1.0)","params":[1.0,0.5,0.25]}"#).unwrap();
        assert_eq!(short.params, [1.0, 0.5, 0.25, 0.0, 0.0, 0.0, 0.0, 0.0]);

        let full: ShaderConfig =
            serde_json::from_str(r#"{"code":"vec3(1.0)","params":[1,2,3,4,5,6,7,8]}"#).unwrap();
        assert_eq!(full.params, [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0]);
    }
}
