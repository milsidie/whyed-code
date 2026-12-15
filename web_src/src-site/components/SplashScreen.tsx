import { useEffect, useState } from 'react';

interface Props {
  onComplete: () => void;
}

export default function SplashScreen({ onComplete }: Props) {
  const [progress, setProgress] = useState(0);
  const [status, setStatus] = useState('Инициализация...');
  const [isFading, setIsFading] = useState(false);

  useEffect(() => {
    const timers: ReturnType<typeof setTimeout>[] = [];

    timers.push(setTimeout(() => {
      setProgress(30);
      setStatus('Загрузка модулей...');
    }, 500));

    timers.push(setTimeout(() => {
      setProgress(70);
      setStatus('Подключение к сети...');
    }, 1500));

    timers.push(setTimeout(() => {
      setProgress(100);
      setStatus('Готово!');
    }, 2500));

    timers.push(setTimeout(() => {
      playChime();
      setIsFading(true);
    }, 3200));

    timers.push(setTimeout(() => {
      onComplete();
    }, 4000));

    return () => timers.forEach(clearTimeout);
  }, [onComplete]);

  const playChime = () => {
    try {
      const AudioContext = window.AudioContext || (window as any).webkitAudioContext;
      if (!AudioContext) return;

      const ctx = new AudioContext();
      const now = ctx.currentTime;
      const notes = [523.25, 659.25, 783.99, 1046.50];

      notes.forEach((freq, index) => {
        const osc = ctx.createOscillator();
        const gain = ctx.createGain();

        osc.type = 'sine';
        osc.frequency.setValueAtTime(freq, now + index * 0.1);

        gain.gain.setValueAtTime(0, now + index * 0.1);
        gain.gain.linearRampToValueAtTime(0.15, now + index * 0.1 + 0.05);
        gain.gain.exponentialRampToValueAtTime(0.001, now + index * 0.1 + 1.5);

        osc.connect(gain);
        gain.connect(ctx.destination);

        osc.start(now + index * 0.1);
        osc.stop(now + index * 0.1 + 2);
      });
    } catch (e) {
      console.warn("Audio error:", e);
    }
  };

  return (
    <div className={`splash-container ${isFading ? 'fade-out' : ''}`}>
      <div className="splash-wallpaper"></div>

      <div className="splash-content">
        <div className="splash-logo">твоя Whyed</div>

        <div className="splash-progress-container">
          <div className="splash-progress" style={{ width: `${progress}%` }}></div>
        </div>

        <div className={`splash-status ${progress > 0 ? 'visible' : ''}`}>
          {status}
        </div>
      </div>
    </div>
  );
}
