export const PANEL_CSS = `
:host {
  all: initial;
}

.av-shell {
  position: fixed;
  top: 64px;
  right: 16px;
  z-index: 2147483647;
  font-family: -apple-system, BlinkMacSystemFont, "Segoe UI", Roboto, sans-serif;
  color: #f4f4f5;
  -webkit-font-smoothing: antialiased;
}

.av-pill {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  background: rgba(11, 11, 15, 0.9);
  color: #ffffff;
  border: 1px solid rgba(255, 255, 255, 0.16);
  border-radius: 999px;
  padding: 5px 10px;
  font-size: 11px;
  font-weight: 600;
  line-height: 1;
  cursor: pointer;
  opacity: 0.9;
  box-shadow: 0 8px 22px rgba(0, 0, 0, 0.45);
  backdrop-filter: blur(10px);
  transition: opacity 0.15s, border-color 0.15s, background 0.15s;
}

.av-pill:hover {
  opacity: 1;
  border-color: rgba(255, 255, 255, 0.4);
  background: #14141a;
}

.av-dot {
  width: 5px;
  height: 5px;
  border-radius: 999px;
  background: #22c55e;
  box-shadow: 0 0 6px rgba(34, 197, 94, 0.8);
}

.av-dot.idle {
  background: #a1a1aa;
  box-shadow: none;
}

.av-card {
  width: 316px;
  background: #0b0b0f;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 14px;
  box-shadow: 0 18px 48px rgba(0, 0, 0, 0.7);
  overflow: hidden;
  font-size: 11.5px;
}

.av-header {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 8px 11px;
  border-bottom: 1px solid rgba(255, 255, 255, 0.08);
  background: #111116;
}

.av-brand {
  display: flex;
  align-items: center;
  gap: 7px;
  font-size: 11px;
  font-weight: 700;
  letter-spacing: 0.08em;
  color: #ffffff;
}

.av-header-actions {
  display: flex;
  align-items: center;
  gap: 4px;
}

.av-icon-btn {
  display: inline-flex;
  align-items: center;
  justify-content: center;
  background: transparent;
  border: 1px solid transparent;
  border-radius: 7px;
  color: #a1a1aa;
  cursor: pointer;
  padding: 4px 6px;
  font-size: 11px;
  gap: 4px;
}

.av-icon-btn:hover {
  color: #ffffff;
  background: rgba(255, 255, 255, 0.07);
  border-color: rgba(255, 255, 255, 0.12);
}

.av-tabs {
  display: flex;
  gap: 5px;
  padding: 8px 12px 0;
  overflow-x: auto;
}

.av-tab {
  display: inline-flex;
  align-items: center;
  gap: 5px;
  border-radius: 999px;
  padding: 4px 9px;
  font-size: 10px;
  font-weight: 600;
  border: 1px solid rgba(255, 255, 255, 0.1);
  background: #131319;
  color: #a1a1aa;
  cursor: pointer;
  white-space: nowrap;
  max-width: 140px;
}

.av-tab.active {
  background: #ffffff;
  color: #09090b;
  border-color: #ffffff;
}

.av-body {
  padding: 10px 11px;
  display: flex;
  flex-direction: column;
  gap: 8px;
}

.av-meta {
  display: flex;
  gap: 10px;
  align-items: center;
}

.av-thumb {
  width: 68px;
  height: 44px;
  border-radius: 8px;
  object-fit: cover;
  background: #18181f;
  border: 1px solid rgba(255, 255, 255, 0.1);
  flex-shrink: 0;
  display: flex;
  align-items: center;
  justify-content: center;
  color: #a1a1aa;
}

.av-meta-text {
  min-width: 0;
  flex: 1;
}

.av-title {
  font-size: 12px;
  font-weight: 600;
  color: #ffffff;
  white-space: nowrap;
  overflow: hidden;
  text-overflow: ellipsis;
}

.av-sub {
  margin-top: 4px;
  display: flex;
  align-items: center;
  gap: 6px;
  flex-wrap: wrap;
  font-size: 10px;
  color: #a1a1aa;
}

.av-badge {
  border: 1px solid rgba(255, 255, 255, 0.16);
  background: rgba(255, 255, 255, 0.06);
  color: #f4f4f5;
  border-radius: 4px;
  padding: 1px 5px;
  font-family: ui-monospace, monospace;
  font-size: 9.5px;
  text-transform: uppercase;
}

.av-controls-row {
  display: flex;
  gap: 6px;
  align-items: center;
}

.av-select {
  flex: 1;
  min-width: 0;
  background: #14141a;
  color: #f4f4f5;
  border: 1px solid rgba(255, 255, 255, 0.14);
  border-radius: 9px;
  padding: 7px 9px;
  font-size: 11px;
  outline: none;
}

.av-select:focus {
  border-color: rgba(255, 255, 255, 0.45);
}

.av-audio-toggle {
  display: inline-flex;
  align-items: center;
  gap: 4px;
  padding: 7px 9px;
  border-radius: 9px;
  border: 1px solid rgba(255, 255, 255, 0.14);
  background: #14141a;
  color: #d4d4d8;
  font-size: 11px;
  font-weight: 500;
  cursor: pointer;
  white-space: nowrap;
}

.av-audio-toggle.active {
  background: #ffffff;
  color: #09090b;
  border-color: #ffffff;
  font-weight: 600;
}

.av-audio-toggle:disabled {
  opacity: 0.4;
  cursor: not-allowed;
}

.av-primary-btn {
  width: 100%;
  display: inline-flex;
  align-items: center;
  justify-content: center;
  gap: 6px;
  background: #ffffff;
  color: #09090b;
  border: none;
  border-radius: 999px;
  padding: 8px 14px;
  font-size: 12px;
  font-weight: 700;
  cursor: pointer;
}

.av-primary-btn:hover:not(:disabled) {
  background: #e4e4e7;
}

.av-primary-btn:disabled {
  opacity: 0.45;
  cursor: not-allowed;
}

.av-warn {
  border: 1px solid rgba(244, 63, 94, 0.35);
  background: rgba(244, 63, 94, 0.12);
  color: #fda4af;
  border-radius: 9px;
  padding: 8px 10px;
  font-size: 11px;
  line-height: 1.4;
}

.av-info {
  border: 1px solid rgba(255, 255, 255, 0.12);
  background: rgba(255, 255, 255, 0.04);
  color: #d4d4d8;
  border-radius: 9px;
  padding: 8px 10px;
  font-size: 11px;
  line-height: 1.4;
}

.av-progress-box {
  background: #131319;
  border: 1px solid rgba(255, 255, 255, 0.1);
  border-radius: 10px;
  padding: 9px 10px;
  display: flex;
  flex-direction: column;
  gap: 6px;
}

.av-progress-top {
  display: flex;
  justify-content: space-between;
  font-size: 11px;
  color: #e4e4e7;
}

.av-bar-track {
  width: 100%;
  height: 5px;
  border-radius: 999px;
  background: rgba(255, 255, 255, 0.1);
  overflow: hidden;
}

.av-bar-fill {
  height: 100%;
  background: #ffffff;
  border-radius: 999px;
  transition: width 200ms ease;
}

.av-footer {
  display: flex;
  align-items: center;
  justify-content: space-between;
  padding: 0 12px 10px;
  font-size: 10px;
  color: #71717a;
}

.av-link-btn {
  background: none;
  border: none;
  padding: 0;
  color: #a1a1aa;
  font-size: 10px;
  cursor: pointer;
  text-decoration: underline;
}

.av-link-btn:hover {
  color: #ffffff;
}
`;
