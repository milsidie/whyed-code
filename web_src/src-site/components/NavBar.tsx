import HomeIcon from '../assets/icons/Home.svg';
import PluginsIcon from '../assets/icons/Plugins.svg';
import CommandIcon from '../assets/icons/Command.svg';
import ModelIcon from '../assets/icons/Model.svg';
import VoiceIcon from '../assets/icons/Voice.svg';
import AIIcon from '../assets/icons/AI.svg';
import SettingsIcon from '../assets/icons/Settings.svg';

interface Props {
  activeTab: 'chat' | 'plugins';
  onTabChange: (tab: 'chat' | 'plugins') => void;
}

export default function NavBar({ activeTab, onTabChange }: Props) {
  return (
    <div className="nav-container">
      <div className="nav-bar">
        <div className="nav-item-wrapper">
          <a href="#" className={`nav-item ${activeTab === 'chat' ? 'active' : ''}`} onClick={(e) => { e.preventDefault(); onTabChange('chat'); }}>
            <img src={HomeIcon} alt="Home" />
          </a>
        </div>
        <div className="nav-item-wrapper">
          <a href="#" className={`nav-item ${activeTab === 'plugins' ? 'active' : ''}`} onClick={(e) => { e.preventDefault(); onTabChange('plugins'); }}>
            <img src={PluginsIcon} alt="Plugins" />
          </a>
        </div>
        <div className="nav-item-wrapper">
          <a href="#" className="nav-item disabled">
            <img src={CommandIcon} alt="Command" />
          </a>
          <span className="dev-badge">DEV</span>
        </div>
        <div className="nav-item-wrapper">
          <a href="#" className="nav-item disabled">
            <img src={ModelIcon} alt="Model" />
          </a>
          <span className="dev-badge">DEV</span>
        </div>
        <div className="nav-item-wrapper">
          <a href="#" className="nav-item disabled">
            <img src={VoiceIcon} alt="Voice" />
          </a>
          <span className="dev-badge">DEV</span>
        </div>
        <div className="nav-item-wrapper">
          <a href="#" className="nav-item disabled">
            <img src={AIIcon} alt="AI" />
          </a>
          <span className="dev-badge">DEV</span>
        </div>
        <div className="nav-item-wrapper">
          <a href="#" className="nav-item disabled">
            <img src={SettingsIcon} alt="Settings" />
          </a>
          <span className="dev-badge">DEV</span>
        </div>
      </div>
    </div>
  );
}