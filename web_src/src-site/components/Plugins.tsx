import { useState, useEffect } from 'react';
import type { Plugin } from '../types';

const initialPlugins: Plugin[] = [
  { id: 'web', title: 'Веб-поиск', description: 'Позволяет Whyed искать актуальную информацию в интернете и давать ссылки на источники.', icon: 'globe', installed: false },
  { id: 'pdf', title: 'Чтение PDF', description: 'Загружайте документы, и Whyed сможет читать их, делать выжимки и отвечать на вопросы по тексту.', icon: 'file', installed: false },
  { id: 'discord', title: 'Discord Бот', description: 'Интеграция с Discord. Добавьте Whyed на свой сервер, чтобы общаться с ней вместе с друзьями.', icon: 'message-circle', installed: false },
  { id: 'notion', title: 'Синхронизация с Notion', description: 'Синхронизация заметок и списков дел. Whyed будет помнить ваши планы и напоминать о них.', icon: 'grid', installed: false },
  { id: 'python', title: 'Интерпретатор кода', description: 'Выполнение Python-кода прямо в чате. Идеально для анализа данных, математики и построения графиков.', icon: 'code', installed: false },
  { id: 'youtube', title: 'YouTube Плеер', description: 'Позволяет Whyed открывать видео, музыку и результаты поиска прямо из чата.', icon: 'play', installed: false },
];

const getIcon = (name: string) => {
  switch (name) {
    case 'globe': return <svg viewBox="0 0 24 24"><circle cx="12" cy="12" r="10"/><path d="M2 12h20M12 2a15.3 15.3 0 0 1 4 10 15.3 15.3 0 0 1-4 10 15.3 15.3 0 0 1-4-10 15.3 15.3 0 0 1 4-10z"/></svg>;
    case 'file': return <svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/><line x1="16" y1="13" x2="8" y2="13"/><line x1="16" y1="17" x2="8" y2="17"/><polyline points="10 9 9 9 8 9"/></svg>;
    case 'message-circle': return <svg viewBox="0 0 24 24"><path d="M21 15a2 2 0 0 1-2 2H7l-4 4V5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2z"/></svg>;
    case 'grid': return <svg viewBox="0 0 24 24"><rect x="3" y="3" width="18" height="18" rx="2" ry="2"/><line x1="3" y1="9" x2="21" y2="9"/><line x1="9" y1="21" x2="9" y2="9"/></svg>;
    case 'code': return <svg viewBox="0 0 24 24"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>;
    case 'play': return <svg viewBox="0 0 24 24"><polygon points="5 3 19 12 5 21 5 3"/></svg>;
    default: return null;
  }
};

export default function Plugins() {
  const [plugins, setPlugins] = useState<Plugin[]>(initialPlugins);

  useEffect(() => {
    const saved = localStorage.getItem('yuki_plugins');
    if (saved) {
      try {
        const installedIds: string[] = JSON.parse(saved);
        setPlugins(prev => prev.map(p => ({ ...p, installed: installedIds.includes(p.id) })));
      } catch {}
    }
  }, []);

  const togglePlugin = (id: string) => {
    setPlugins(prev => {
      const next = prev.map(p => (p.id === id ? { ...p, installed: !p.installed } : p));
      const installedIds = next.filter(p => p.installed).map(p => p.id);
      localStorage.setItem('yuki_plugins', JSON.stringify(installedIds));
      return next;
    });
  };

  return (
    <div className="plugins-page">
      <div className="plugins-header">
        <span className="hand-text">вот что я умею</span>
        <h2>Плагины</h2>
      </div>

      <div className="plugins-grid">
        {plugins.map((plugin) => (
          <div key={plugin.id} className="plugin-card">
            <div className="plugin-top">
              <div className="plugin-icon">
                {getIcon(plugin.icon)}
              </div>
              <div className="plugin-text">
                <h3 className="plugin-title">{plugin.title}</h3>
                <p className="plugin-desc">{plugin.description}</p>
              </div>
            </div>
            <div className="plugin-actions">
              {plugin.id !== 'youtube' ? (
                <button className="plugin-btn" disabled>Скоро</button>
              ) : plugin.installed ? (
                <button className="plugin-btn delete" onClick={() => togglePlugin(plugin.id)}>
                  <svg viewBox="0 0 24 24"><path d="M3 6h18M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>
                  Удалить
                </button>
              ) : (
                <button className="plugin-btn install-btn" onClick={() => togglePlugin(plugin.id)}>Установить</button>
              )}
            </div>
          </div>
        ))}
      </div>
    </div>
  );
}