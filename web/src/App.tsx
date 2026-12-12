import { Navigate, Route, Routes } from 'react-router-dom'
import { ChainProfileEditorPage } from '@/chain-editor/ChainProfileEditorPage'
import { ChainProfileManagementPage } from '@/chain-editor/ChainProfileManagementPage'
import { I18nProvider } from '@/i18n'
import { EverydayStudioPage } from '@/v2/EverydayStudioPage'
import { DeveloperPage } from '@/v2/dev/DeveloperPage'
import { ThemeProvider } from '@/v2/theme'

export default function App() {
  return (
    <ThemeProvider>
      <I18nProvider>
        <Routes>
          <Route path="/" element={<EverydayStudioPage />} />
          <Route path="/dev" element={<DeveloperPage />} />
          <Route path="/dev/chain-profiles" element={<ChainProfileManagementPage />} />
          <Route
            path="/dev/chain-profiles/new"
            element={<Navigate to="/dev/chain-profiles/new/edit" replace />}
          />
          <Route path="/dev/chain-profiles/:id/edit" element={<ChainProfileEditorPage />} />
          <Route path="/chain-profiles" element={<ChainProfileManagementPage />} />
          <Route
            path="/chain-profiles/new"
            element={<Navigate to="/chain-profiles/new/edit" replace />}
          />
          <Route path="/chain-profiles/:id/edit" element={<ChainProfileEditorPage />} />
          <Route path="*" element={<Navigate to="/" replace />} />
        </Routes>
      </I18nProvider>
    </ThemeProvider>
  )
}
