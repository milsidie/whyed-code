import { useEffect, useState } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import CloseIcon from '../assets/icons/program-icon/close.svg';
import MaximizeIcon from '../assets/icons/program-icon/maximize.svg';
import MinimizeIcon from '../assets/icons/program-icon/minimize.svg';

function currentWindow() {
  try {
    return getCurrentWindow();
  } catch {
    return null;
  }
}

export default function WindowMenu() {
  const [isMaximized, setIsMaximized] = useState(false);

  useEffect(() => {
    const win = currentWindow();
    if (!win) return;
    let unlisten: (() => void) | undefined;
    win
      .isMaximized()
      .then(setIsMaximized)
      .catch(() => undefined);
    win
      .onResized(async () => {
        setIsMaximized(await win.isMaximized().catch(() => false));
      })
      .then((handler) => {
        unlisten = handler;
      })
      .catch(() => undefined);
    return () => {
      unlisten?.();
    };
  }, []);

  const handleMinimize = async () => {
    await currentWindow()?.minimize().catch(() => undefined);
  };

  const handleMaximize = async () => {
    const win = currentWindow();
    if (!win) return;
    await win.toggleMaximize().catch(() => undefined);
    setIsMaximized(await win.isMaximized().catch(() => false));
  };

  const handleClose = async () => {
    await currentWindow()?.close().catch(() => undefined);
  };

  return (
    <div className="top-right-menu" onContextMenu={(e) => e.preventDefault()}>
      <button
        className="window-btn"
        onClick={handleMinimize}
        aria-label="Свернуть"
      >
        <img src={MinimizeIcon} alt="minimize" />
      </button>

      <button
        className="window-btn maximize"
        onClick={handleMaximize}
        aria-label={isMaximized ? 'Восстановить' : 'Развернуть'}
      >
        <img
          src={MaximizeIcon}
          alt="maximize"
          style={{ transform: isMaximized ? 'rotate(180deg)' : 'none' }}
        />
      </button>

      <button
        className="window-btn close"
        onClick={handleClose}
        aria-label="Закрыть"
      >
        <img src={CloseIcon} alt="close" />
      </button>
    </div>
  );
}
