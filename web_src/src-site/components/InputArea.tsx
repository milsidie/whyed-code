import { useState, useRef, ChangeEvent } from 'react';
import type { AttachedFile } from '../types';

interface Props {
  onSend: (text: string, files: AttachedFile[], searchEnabled: boolean) => void;
  disabled?: boolean;
}

export default function InputArea({ onSend, disabled }: Props) {
  const [text, setText] = useState('');
  const [isSearch, setIsSearch] = useState(false);
  const [files, setFiles] = useState<AttachedFile[]>([]);
  const [isMenuOpen, setIsMenuOpen] = useState(false);
  
  const imageInputRef = useRef<HTMLInputElement>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);
  const menuRef = useRef<HTMLDivElement>(null);

  const handleSend = () => {
    if (disabled) return;
    if (!text.trim() && files.length === 0) return;
    onSend(text, files, isSearch);
    setText('');
    setFiles([]);
  };

  const formatSize = (bytes: number) => {
    if (bytes === 0) return '0 B';
    const k = 1024;
    const sizes = ['B', 'KB', 'MB', 'GB'];
    const i = Math.floor(Math.log(bytes) / Math.log(k));
    return parseFloat((bytes / Math.pow(k, i)).toFixed(1)) + ' ' + sizes[i];
  };

  const handleFileSelect = (e: ChangeEvent<HTMLInputElement>, type: 'image' | 'file') => {
    if (e.target.files) {
      const availableSlots = 10 - files.length;
      const newFiles = Array.from(e.target.files).slice(0, availableSlots);

      const mappedFiles: AttachedFile[] = newFiles.map(file => ({
        id: Math.random().toString(36).substring(7),
        url: type === 'image' ? URL.createObjectURL(file) : '',
        name: file.name,
        size: formatSize(file.size),
        type
      }));

      setFiles(prev => [...prev, ...mappedFiles]);
    }
    if (e.target) e.target.value = '';
    setIsMenuOpen(false);
  };

  const removeFile = (id: string) => {
    setFiles(prev => {
      const fileToRemove = prev.find(f => f.id === id);
      if (fileToRemove?.url) URL.revokeObjectURL(fileToRemove.url);
      return prev.filter(f => f.id !== id);
    });
  };

  return (
    <div className="input-area-wrapper" onClick={() => setIsMenuOpen(false)}>
      {files.length > 0 && (
        <div className="attached-area" onClick={(e) => e.stopPropagation()}>
          {files.map(file => (
            file.type === 'image' ? (
              <div key={file.id} className="attached-image-wrapper">
                <img src={file.url} alt="attachment" className="attached-image" />
                <button className="remove-btn" onClick={() => removeFile(file.id)}>
                  <svg viewBox="0 0 24 24"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                </button>
              </div>
            ) : (
              <div key={file.id} className="attached-doc">
                <div className="doc-icon">
                  <svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>
                </div>
                <div className="doc-info">
                  <span className="doc-name">{file.name}</span>
                  <span className="doc-size">{file.size}</span>
                </div>
                <button className="remove-doc-btn" onClick={() => removeFile(file.id)}>
                  <svg viewBox="0 0 24 24"><line x1="18" y1="6" x2="6" y2="18"/><line x1="6" y1="6" x2="18" y2="18"/></svg>
                </button>
              </div>
            )
          ))}
        </div>
      )}

      <div className="input-box" onClick={(e) => e.stopPropagation()}>
        <div className="input-top">
          <div className="plus-menu-container" ref={menuRef}>
            <button 
              className={`icon-btn ${isMenuOpen ? 'active' : ''}`}
              onClick={() => setIsMenuOpen(!isMenuOpen)}
              disabled={files.length >= 10}
            >
              <svg viewBox="0 0 24 24" style={{ transform: isMenuOpen ? 'rotate(45deg)' : 'none', transition: 'transform 0.2s' }}>
                <path d="M12 5v14M5 12h14"/>
              </svg>
            </button>

            {isMenuOpen && (
              <div className="dropdown-menu">
                <button className="dropdown-item" onClick={() => fileInputRef.current?.click()}>
                  <svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>
                  Файлы
                </button>
                <button className="dropdown-item" onClick={() => imageInputRef.current?.click()}>
                  <svg viewBox="0 0 24 24"><path d="M21.44 11.05l-9.19 9.19a6 6 0 0 1-8.49-8.49l9.19-9.19a4 4 0 0 1 5.66 5.66l-9.2 9.19a2 2 0 0 1-2.83-2.83l8.49-8.48"/></svg>
                  Фото
                </button>
              </div>
            )}
          </div>

          <input
            type="text"
            placeholder="Спроси о чём угодно..."
            value={text}
            onChange={(e) => setText(e.target.value)}
            onKeyDown={(e) => e.key === 'Enter' && handleSend()}
            autoComplete="off"
            maxLength={20000}
            disabled={disabled}
          />

          <input
            type="file"
            multiple
            accept=".png, .jpg, .jpeg, .webp, .gif, .svg, .bmp"
            ref={imageInputRef}
            onChange={(e) => handleFileSelect(e, 'image')}
            style={{ display: 'none' }}
          />
          <input
            type="file"
            multiple
            accept=".exe, .zip, .rar, .7z, .tar, .gz, .pdf, .doc, .docx, .txt, .mp3, .mp4, .ps1"
            ref={fileInputRef}
            onChange={(e) => handleFileSelect(e, 'file')}
            style={{ display: 'none' }}
          />

          <button className="send-btn" onClick={handleSend} disabled={disabled}>
            <svg viewBox="0 0 24 24"><path d="M22 2L11 13"/><path d="M22 2l-7 20-4-9-9-4 20-7z"/></svg>
          </button>
        </div>

        <div className="input-divider"></div>

        <div className="input-bottom">
          <div className="input-actions-right">
            <button className={`bottom-action ${isSearch ? 'active' : ''}`} onClick={() => setIsSearch(!isSearch)}>
              <svg viewBox="0 0 24 24"><circle cx="11" cy="11" r="8"/><line x1="21" y1="21" x2="16.65" y2="16.65"/></svg>
              Поиск
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}