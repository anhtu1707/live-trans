import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';
import './styles/tokens.css';
import './styles/app.css';
import App from './App';
import { OverlayView } from './components/OverlayView';

const params = new URLSearchParams(window.location.search);
const isOverlay = params.get('view') === 'overlay';
if (isOverlay) {
  document.documentElement.classList.add('overlay-window');
}

const container = document.getElementById('root');
if (!container) {
  throw new Error('Live Trans root element is missing');
}

createRoot(container).render(
  <StrictMode>{isOverlay ? <OverlayView /> : <App />}</StrictMode>,
);
