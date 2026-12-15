import { useState } from 'react';
import Chat from './components/Chat';
import Plugins from './components/Plugins';
import NavBar from './components/NavBar';
import WindowMenu from './components/WindowMenu';
import Sidebar from './components/Sidebar';
import SplashScreen from './components/SplashScreen';
import './styles/splash.css';

export default function App() {
  const [isLoading, setIsLoading] = useState(true);
  const [activeTab, setActiveTab] = useState<'chat' | 'plugins'>('chat');
  const [activeSidebarIcon, setActiveSidebarIcon] = useState('chat');

  if (isLoading) {
    return <SplashScreen onComplete={() => setIsLoading(false)} />;
  }

  return (
    <div className="app-window">
      <div className="astra-wallpaper">
        <div className="astra-wallpaper__lamp"></div>
        <div className="astra-wallpaper__texture"></div>
      </div>

      <div className="titlebar" data-tauri-drag-region>
        <div className="titlebar__title">Whyed</div>
        <WindowMenu />
      </div>

      <div className="content-layer">
        <NavBar activeTab={activeTab} onTabChange={setActiveTab} />

        {activeTab === 'chat' && (
          <Sidebar activeIcon={activeSidebarIcon} onIconChange={setActiveSidebarIcon} />
        )}

        <div className={`tab-content ${activeTab === 'chat' ? 'active' : ''}`}>
          {activeTab === 'chat' && <Chat />}
        </div>

        <div className={`tab-content ${activeTab === 'plugins' ? 'active' : ''}`}>
          {activeTab === 'plugins' && <Plugins />}
        </div>
      </div>
    </div>
  );
}