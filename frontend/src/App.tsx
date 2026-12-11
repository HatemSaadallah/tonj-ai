import { BrowserRouter, Routes, Route } from 'react-router-dom';
import { LoginPage } from '@/features/auth/LoginPage';
import { DashboardPage } from '@/features/lobby/DashboardPage';
import { MatchPage } from '@/features/match/MatchPage';

function App() {
  return (
    <div className="parlour-app">
      <BrowserRouter>
        <Routes>
          <Route path="/" element={<DashboardPage />} />
          <Route path="/login" element={<LoginPage />} />
          <Route path="/match/:id" element={<MatchPage />} />
        </Routes>
      </BrowserRouter>
    </div>
  );
}

export default App;
