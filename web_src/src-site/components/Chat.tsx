import { useState, useRef, useEffect } from 'react';
import { getCurrentWindow } from '@tauri-apps/api/window';
import InputArea from './InputArea';
import MessageText from './MessageText';
import type { Message, AttachedFile } from '../types';
import { getGreeting, isTauri, openExternal, sendChat } from '../utils/backend';

export default function Chat() {
  const [messages, setMessages] = useState<Message[]>([]);
  const [showGreeting, setShowGreeting] = useState(true);
  const [openTraces, setOpenTraces] = useState<Record<string, boolean>>({});
  const [isTyping, setIsTyping] = useState(false);
  const chatMessagesRef = useRef<HTMLDivElement>(null);

  const [greetingText, setGreetingText] = useState('Привет!');

  useEffect(() => {
    const hour = new Date().getHours();
    let text = 'Доброй ночи';
    if (hour >= 5 && hour < 12) text = 'Доброе утро';
    else if (hour >= 12 && hour < 18) text = 'Добрый день';
    else if (hour >= 18 && hour < 23) text = 'Добрый вечер';
    if (isTauri()) {
      getGreeting()
        .then((greeting) => {
          setGreetingText(greeting.name ? `${text}, ${greeting.name}!` : `${text}!`);
        })
        .catch(() => {
          setGreetingText(`${text}!`);
        });
    } else {
      setGreetingText(`${text}!`);
    }
  }, []);

  useEffect(() => {
    if (chatMessagesRef.current) {
      chatMessagesRef.current.scrollTo({
        top: chatMessagesRef.current.scrollHeight,
        behavior: 'smooth',
      });
    }
  }, [messages, isTyping, openTraces]);

  useEffect(() => {
    const saved = localStorage.getItem('yuki_messages');
    if (saved) {
      try {
        const loaded: Message[] = JSON.parse(saved);
        if (loaded.length > 0) {
          setMessages(loaded);
          setShowGreeting(false);
        }
      } catch {}
    }
  }, []);

  const persist = (msgs: Message[]) => {
    try {
      const sanitized = msgs.map((msg) => ({
        ...msg,
        attachments: msg.attachments?.map((file) => ({ ...file, url: '' })),
      }));
      localStorage.setItem('yuki_messages', JSON.stringify(sanitized));
    } catch {}
  };

  const toggleTrace = (id: string) => {
    setOpenTraces((prev) => ({ ...prev, [id]: !prev[id] }));
  };

  const handleSend = async (text: string, files: AttachedFile[], searchEnabled: boolean) => {
    if (!text.trim() && files.length === 0) return;
    setShowGreeting(false);

    const userMsg: Message = {
      id: Date.now().toString(),
      text,
      sender: 'user',
      attachments: files,
    };
    setMessages((prev) => {
      const next = [...prev, userMsg];
      persist(next);
      return next;
    });

    setIsTyping(true);

    if (!text.trim()) {
      setIsTyping(false);
      const botMsg: Message = {
        id: (Date.now() + 1).toString(),
        text: 'Я вижу вложения, но читать файлы я пока не умею. Напишите текстом, что вам нужно.',
        sender: 'bot',
      };
      setMessages((prev) => {
        const next = [...prev, botMsg];
        persist(next);
        return next;
      });
      return;
    }

    try {
      const data = await sendChat(text, searchEnabled);

      if (data.intent === 'clear') {
        localStorage.removeItem('yuki_messages');
        setMessages([]);
        setShowGreeting(true);
        setIsTyping(false);
        return;
      }

      if (data.intent === 'open' && data.action?.url) {
        const installedPlugins = JSON.parse(localStorage.getItem('yuki_plugins') || '[]') as string[];
        if (data.action.url.includes('youtube.com') && !installedPlugins.includes('youtube')) {
          setIsTyping(false);
          const botMsg: Message = {
            id: (Date.now() + 1).toString(),
            text: 'Ой, кажется, у меня не установлен плагин для YouTube. Пожалуйста, загляни во вкладку «Плагины» и установи «YouTube Плеер», чтобы я могла включать музыку.',
            sender: 'bot',
          };
          setMessages((prev) => {
            const next = [...prev, botMsg];
            persist(next);
            return next;
          });
          return;
        }
        await openExternal(data.action.url).catch(() => undefined);
      }

      setIsTyping(false);
      const botMsg: Message = {
        id: data.id,
        text: data.response,
        sender: 'bot',
        action: data.action || undefined,
      };
      setMessages((prev) => {
        const next = [...prev, botMsg];
        persist(next);
        return next;
      });

      if (data.intent === 'exit' && isTauri()) {
        setTimeout(() => {
          getCurrentWindow().close().catch(() => undefined);
        }, 800);
      }
    } catch {
      setIsTyping(false);
      const botMsg: Message = {
        id: (Date.now() + 1).toString(),
        text: 'Не удалось связаться с бэкендом приложения. Запустите приложение через Tauri.',
        sender: 'bot',
      };
      setMessages((prev) => {
        const next = [...prev, botMsg];
        persist(next);
        return next;
      });
    }
  };

  const ActionIcon = () => (
    <svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeLinecap="round" strokeWidth="1.5" aria-hidden="true">
      <path d="M2 12C2 7.29 2 4.93 3.46 3.46C4.93 2 7.29 2 12 2C16.71 2 19.07 2 20.54 3.46C22 4.93 22 7.29 22 12C22 16.71 22 19.07 20.54 20.54C19.07 22 16.71 22 12 22C7.29 22 4.93 22 3.46 20.54C2 19.07 2 16.71 2 12Z"></path>
      <path d="M2 9.5H22"></path>
      <path d="M9 21.98L9 9.5"></path>
      <path strokeLinejoin="round" d="M12 6H12"></path>
      <path strokeLinejoin="round" d="M9 6H9"></path>
      <path strokeLinejoin="round" d="M6 6H6"></path>
    </svg>
  );

  return (
    <div className="chat-container">
      <div className={`chat-messages ${!showGreeting ? 'active' : ''}`} ref={chatMessagesRef}>
        {messages.map((msg) => (
          <div key={msg.id} className={`message-row ${msg.sender}`}>
            <div className={`message ${msg.sender}`}>
              {msg.attachments && msg.attachments.length > 0 && (
                <div className="message-attachments">
                  {msg.attachments.map((file) =>
                    file.type === 'image' && file.url ? (
                      <img key={file.id} src={file.url} alt="attachment" className="message-attachment-image" />
                    ) : (
                      <div key={file.id} className="message-attachment-doc">
                        <div className="msg-doc-icon">
                          <svg viewBox="0 0 24 24"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z" /><polyline points="14 2 14 8 20 8" /></svg>
                        </div>
                        <div className="msg-doc-info">
                          <span className="msg-doc-name">{file.name}</span>
                          <span className="msg-doc-size">{file.size}</span>
                        </div>
                      </div>
                    ),
                  )}
                </div>
              )}

              {msg.action && (
                <div className="aam-trace">
                  <button
                    type="button"
                    className="aam-trace__head"
                    onClick={() => toggleTrace(msg.id)}
                  >
                    <span className="aam-trace__glyph">
                      <ActionIcon />
                    </span>
                    <span className="aam-trace__label">
                      <strong>{msg.action.label}</strong>
                    </span>
                    <span className={`aam-trace__chevron ${openTraces[msg.id] ? 'open' : ''}`}>
                      <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeLinecap="round" strokeLinejoin="round" strokeWidth="1.5" aria-hidden="true">
                        <path d="M19 9L12 15L5 9"></path>
                      </svg>
                    </span>
                  </button>
                  <div className={`aam-trace__details ${openTraces[msg.id] ? 'open' : ''}`}>
                    <div className="aam-trace__inner">
                      <pre className="aam-trace__code">{msg.action.sublabel}</pre>
                      <a
                        href={msg.action.url}
                        onClick={(event) => {
                          event.preventDefault();
                          const url = msg.action?.url;
                          if (url) openExternal(url).catch(() => undefined);
                        }}
                      >
                        Открыть
                      </a>
                    </div>
                  </div>
                </div>
              )}

              {msg.text &&
                (msg.sender === 'bot' ? (
                  <MessageText text={msg.text} />
                ) : (
                  <div className="message-text">{msg.text}</div>
                ))}
            </div>
          </div>
        ))}

        {isTyping && (
          <div className="message-row bot">
            <div className="message bot">
              <div className="typing-indicator">
                <span className="dot"></span>
                <span className="dot"></span>
                <span className="dot"></span>
              </div>
            </div>
          </div>
        )}
      </div>

      {showGreeting && (
        <div className="greeting-container">
          <h1 className="greeting-title">
            <span className="hand-font">твоя Whyed</span>
          </h1>
          <p className="greeting-subtitle">{greetingText}</p>
        </div>
      )}

      <InputArea onSend={handleSend} disabled={isTyping} />
    </div>
  );
}
