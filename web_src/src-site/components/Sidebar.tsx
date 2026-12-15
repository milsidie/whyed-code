interface Props {
  activeIcon: string;
  onIconChange: (icon: string) => void;
}

export default function Sidebar({ activeIcon, onIconChange }: Props) {
  return (
    <div className="sidebar">
      <button
        className={`sidebar-btn ${activeIcon === 'chat' ? 'active' : ''}`}
        onClick={() => onIconChange('chat')}
        title="Чат"
      >
        <svg viewBox="0 0 24 24">
          <path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z" />
        </svg>
      </button>

      <div className="sidebar-separator" />

      <button
        className="sidebar-btn"
        title="Дашборд (скоро)"
        disabled
      >
        <svg viewBox="0 0 24 24">
          <rect x="3" y="3" width="7" height="9" rx="1" />
          <rect x="14" y="3" width="7" height="5" rx="1" />
          <rect x="14" y="12" width="7" height="9" rx="1" />
          <rect x="3" y="16" width="7" height="5" rx="1" />
        </svg>
      </button>
    </div>
  );
}