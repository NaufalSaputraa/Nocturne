import React from 'react';
import ReactDOM from 'react-dom/client';
import App from './App';
import { MiniPlayerView } from './components/layout/MiniPlayerView';
import './index.css';

const isMiniMode =
  typeof window !== 'undefined' &&
  new URLSearchParams(window.location.search).get('mode') === 'mini';

ReactDOM.createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    {isMiniMode ? <MiniPlayerView /> : <App />}
  </React.StrictMode>,
);
