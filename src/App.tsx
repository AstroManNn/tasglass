export default function App() {
  const modules = [
    { name: 'taskbar', desc: 'Мультимониторный хост Dock и игровой режим' },
    { name: 'dock', desc: 'Закреплённые/открытые окна, drag-and-drop, меню' },
    { name: 'glass_renderer', desc: 'WGPU DX12 + WGSL шейдер Liquid Glass + DWM' },
    { name: 'animations', desc: 'Spring-физика и волна увеличения иконок' },
    { name: 'control_center', desc: 'Центр управления (Wi-Fi, BT, звук, экран)' },
    { name: 'audio / network / bluetooth / display', desc: 'CoreAudio, WinRT Radio, WLAN, WMI/DXVA2' },
    { name: 'notifications / calendar / tray', desc: 'Toast-уведомления, календарь, системный трей' },
    { name: 'windows_integration / window_manager', desc: 'Win32 SetWinEventHook, HICON, AppBar откат' },
    { name: 'settings', desc: 'Персистентность конфигурации через Serde JSON' },
  ];

  return (
    <main className="min-h-screen bg-slate-950 text-slate-100 flex items-center justify-center p-6">
      <div className="max-w-3xl w-full rounded-2xl border border-white/15 bg-slate-900/80 p-8 shadow-2xl space-y-6">
        <div className="space-y-2">
          <p className="text-xs font-semibold uppercase tracking-wider text-sky-400">
            Нативное приложение Windows 11 x64 • Rust + Slint 1.19 + WGPU DX12
          </p>
          <h1 className="text-2xl font-bold text-white">Liquid Glass Taskbar</h1>
          <p className="text-sm text-slate-300 leading-relaxed">
            Полный исходный код нативного Windows-приложения на Rust размещён в файлах проекта
            (<code className="text-sky-300">Cargo.toml</code>,{' '}
            <code className="text-sky-300">src-rust/</code>,{' '}
            <code className="text-sky-300">ui/</code>,{' '}
            <code className="text-sky-300">shaders/liquid_glass.wgsl</code>,{' '}
            <code className="text-sky-300">packaging/</code>).
            Облачная среда AI Studio работает на Linux без компилятора Rust и Windows SDK, поэтому
            финальная сборка <code className="text-sky-300">.exe</code> выполняется локально на
            Windows 11 или через настроенный GitHub Actions workflow.
          </p>
        </div>

        <div className="grid grid-cols-1 sm:grid-cols-2 gap-3">
          {modules.map((m) => (
            <div
              key={m.name}
              className="rounded-xl border border-white/10 bg-white/5 px-4 py-3 space-y-1"
            >
              <div className="font-mono text-xs font-semibold text-sky-300">{m.name}</div>
              <div className="text-xs text-slate-300">{m.desc}</div>
            </div>
          ))}
        </div>

        <div className="rounded-xl border border-sky-400/20 bg-sky-950/30 p-4 space-y-2 text-xs text-slate-200">
          <div className="font-semibold text-sky-300">Сборка release-версии на Windows 11:</div>
          <pre className="font-mono bg-black/40 rounded-lg p-3 overflow-x-auto text-sky-200">
{`cargo build --release --target x86_64-pc-windows-msvc
# или через скрипт:
.\\packaging\\build-release.ps1`}
          </pre>
          <p className="text-slate-400">
            Подробная инструкция по установке, регистрации Sparse MSIX для уведомлений,
            автозапуску и восстановлению стандартной панели Windows приведена в файле{' '}
            <code className="text-slate-200">README.md</code>.
          </p>
        </div>
      </div>
    </main>
  );
}
