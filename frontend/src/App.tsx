import { BrowserRouter, Routes, Route } from 'react-router-dom';
import { Dashboard } from './pages/Dashboard';
import { Login } from './pages/Login';
import { Match } from './pages/Match';

function App() {
  return (
    <div className="bg-slate-900 text-white min-h-screen hero">
      <BrowserRouter>
        <main className="max-w-6xl mx-auto p-6">
          <Routes>
            <Route path="/" element={<Dashboard />} />
            <Route path="/login" element={<Login />} />
            <Route path="/match/:id" element={<Match />} />
          </Routes>
        </main>
      </BrowserRouter>
    </div>
  );
}

export default App;
