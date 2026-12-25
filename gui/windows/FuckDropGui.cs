using System;
using System.Diagnostics;
using System.Drawing;
using System.IO;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Forms;

namespace FuckDropGui
{
    public class MainForm : Form
    {
        private readonly NotifyIcon _trayIcon;
        private readonly TextBox _txtTarget;
        private readonly TextBox _txtPin;
        private readonly TextBox _txtFile;
        private readonly TextBox _txtSaveDir;
        private readonly TextBox _txtLog;
        private readonly Button _btnRecv;
        private readonly Label _lblDrop;
        private Process _recvProc;
        private bool _allowExit = false;

        public MainForm()
        {
            Text = "fuckdrop — 局域网 TLS 加密互传";
            Width = 620;
            Height = 520;
            StartPosition = FormStartPosition.CenterScreen;
            Font = new Font("Microsoft YaHei UI", 9F);
            MinimumSize = new Size(560, 480);

            string baseDir = AppDomain.CurrentDomain.BaseDirectory;
            string defaultRecv = Path.Combine(baseDir, "recv");

            // 拖放区
            _lblDrop = new Label
            {
                Text = "将文件拖放到此处（或点击“选择文件”）\r\n默认走零入侵 LAN TLS 加密直传，不影响 VPN",
                TextAlign = ContentAlignment.MiddleCenter,
                BorderStyle = BorderStyle.FixedSingle,
                BackColor = Color.FromArgb(240, 246, 255),
                ForeColor = Color.FromArgb(28, 72, 130),
                Left = 16,
                Top = 14,
                Width = 572,
                Height = 76,
                Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right,
                AllowDrop = true
            };
            AllowDrop = true;
            DragEnter += OnDragEnter;
            DragDrop += OnDragDrop;
            _lblDrop.DragEnter += OnDragEnter;
            _lblDrop.DragDrop += OnDragDrop;
            Controls.Add(_lblDrop);

            // 发送区
            var lblFile = new Label { Text = "待发文件:", Left = 16, Top = 106, Width = 72 };
            _txtFile = new TextBox { Left = 92, Top = 102, Width = 408, Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right };
            var btnPick = new Button { Text = "选择文件", Left = 508, Top = 100, Width = 80, Anchor = AnchorStyles.Top | AnchorStyles.Right };
            btnPick.Click += (s, e) => PickFile();

            var lblTarget = new Label { Text = "接收地址:", Left = 16, Top = 140, Width = 72 };
            _txtTarget = new TextBox { Left = 92, Top = 136, Width = 220, Text = "127.0.0.1:53318" };
            var lblHint = new Label { Text = "SHA-256 指纹 (可留空):", Left = 324, Top = 140, Width = 142 };
            _txtPin = new TextBox { Left = 92, Top = 168, Width = 496, Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right };
            var lblPin = new Label { Text = "对端指纹:", Left = 16, Top = 172, Width = 72 };
            lblHint.Visible = false;

            var btnDiscover = new Button { Text = "发现局域网节点", Left = 92, Top = 204, Width = 128 };
            btnDiscover.Click += (s, e) => RunCliAsync("discover --timeout-ms 1500");

            var btnSend = new Button
            {
                Text = "TLS 加密发送",
                Left = 230,
                Top = 204,
                Width = 128,
                BackColor = Color.FromArgb(26, 115, 232),
                ForeColor = Color.White,
                FlatStyle = FlatStyle.Flat
            };
            btnSend.Click += (s, e) => SendCurrentFile();

            var btnFp = new Button { Text = "本机指纹", Left = 368, Top = 204, Width = 104 };
            btnFp.Click += (s, e) => RunCliAsync("fingerprint");

            var btnDoctor = new Button { Text = "安全自检", Left = 482, Top = 204, Width = 106, Anchor = AnchorStyles.Top | AnchorStyles.Right };
            btnDoctor.Click += (s, e) => RunCliAsync("doctor");

            // 接收区
            var lblSave = new Label { Text = "保存目录:", Left = 16, Top = 250, Width = 72 };
            _txtSaveDir = new TextBox { Left = 92, Top = 246, Width = 310, Text = defaultRecv, Anchor = AnchorStyles.Top | AnchorStyles.Left | AnchorStyles.Right };
            _btnRecv = new Button { Text = "启动接收", Left = 412, Top = 244, Width = 88, Anchor = AnchorStyles.Top | AnchorStyles.Right };
            _btnRecv.Click += (s, e) => ToggleReceive();
            var btnOpenDir = new Button { Text = "打开目录", Left = 508, Top = 244, Width = 80, Anchor = AnchorStyles.Top | AnchorStyles.Right };
            btnOpenDir.Click += (s, e) => OpenSaveDir();

            // 日志区
            _txtLog = new TextBox
            {
                Left = 16,
                Top = 286,
                Width = 572,
                Height = 180,
                Multiline = true,
                ReadOnly = true,
                ScrollBars = ScrollBars.Vertical,
                Font = new Font("Consolas", 9F),
                Anchor = AnchorStyles.Top | AnchorStyles.Bottom | AnchorStyles.Left | AnchorStyles.Right
            };

            Controls.AddRange(new Control[]
            {
                lblFile, _txtFile, btnPick,
                lblTarget, _txtTarget, lblPin, _txtPin,
                btnDiscover, btnSend, btnFp, btnDoctor,
                lblSave, _txtSaveDir, _btnRecv, btnOpenDir,
                _txtLog
            });

            // 系统托盘
            var trayMenu = new ContextMenu();
            trayMenu.MenuItems.Add("打开主界面", (s, e) => ShowFromTray());
            trayMenu.MenuItems.Add("启动/停止接收", (s, e) => ToggleReceive());
            trayMenu.MenuItems.Add("查看本机指纹", (s, e) => RunCliAsync("fingerprint"));
            trayMenu.MenuItems.Add("-");
            trayMenu.MenuItems.Add("退出", (s, e) =>
            {
                _allowExit = true;
                StopRecvProcess();
                _trayIcon.Visible = false;
                Close();
            });

            _trayIcon = new NotifyIcon
            {
                Icon = SystemIcons.Application,
                Text = "fuckdrop (LAN TLS)",
                ContextMenu = trayMenu,
                Visible = true
            };
            _trayIcon.DoubleClick += (s, e) => ShowFromTray();

            FormClosing += (s, e) =>
            {
                if (!_allowExit)
                {
                    e.Cancel = true;
                    Hide();
                    _trayIcon.ShowBalloonTip(1500, "fuckdrop", "已最小化到系统托盘，双击图标可重新打开。", ToolTipIcon.Info);
                }
            };

            AppendLog("fuckdrop 轻量桌面界面已就绪（默认只走零入侵 LAN TLS 直传，不影响 VPN）。");
            string cli = ResolveCliPath();
            AppendLog("CLI 路径: " + (File.Exists(cli) ? cli : "未找到 fd-cli.exe，请确保与 fd-cli.exe 同目录或位于 bin\\"));
        }

        private void ShowFromTray()
        {
            Show();
            WindowState = FormWindowState.Normal;
            Activate();
        }

        private string ResolveCliPath()
        {
            string dir = AppDomain.CurrentDomain.BaseDirectory;
            string p1 = Path.Combine(dir, "fd-cli.exe");
            if (File.Exists(p1)) return p1;
            string p2 = Path.Combine(dir, "bin", "fd-cli.exe");
            if (File.Exists(p2)) return p2;
            return p1;
        }

        private void OnDragEnter(object sender, DragEventArgs e)
        {
            if (e.Data.GetDataPresent(DataFormats.FileDrop))
            {
                e.Effect = DragDropEffects.Copy;
            }
        }

        private void OnDragDrop(object sender, DragEventArgs e)
        {
            var files = e.Data.GetData(DataFormats.FileDrop) as string[];
            if (files != null && files.Length > 0)
            {
                _txtFile.Text = files[0];
                AppendLog("已拖入文件: " + files[0]);
            }
        }

        private void PickFile()
        {
            using (var dlg = new OpenFileDialog())
            {
                if (dlg.ShowDialog() == DialogResult.OK)
                {
                    _txtFile.Text = dlg.FileName;
                    AppendLog("已选择文件: " + dlg.FileName);
                }
            }
        }

        private void OpenSaveDir()
        {
            string dir = _txtSaveDir.Text.Trim();
            if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
            Process.Start("explorer.exe", dir);
        }

        private void SendCurrentFile()
        {
            string file = _txtFile.Text.Trim();
            string target = _txtTarget.Text.Trim();
            string pin = _txtPin.Text.Trim();
            if (string.IsNullOrEmpty(file) || !File.Exists(file))
            {
                MessageBox.Show("请先拖入或选择一个有效的文件。", "提示", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }
            if (string.IsNullOrEmpty(target))
            {
                MessageBox.Show("请输入接收端地址（例如 192.168.1.10:53318）。", "提示", MessageBoxButtons.OK, MessageBoxIcon.Warning);
                return;
            }

            string args = string.Format("send --to \"{0}\" --file \"{1}\"", target, file);
            if (!string.IsNullOrEmpty(pin))
            {
                args += string.Format(" --pin \"{0}\"", pin);
            }
            RunCliAsync(args);
        }

        private void ToggleReceive()
        {
            if (_recvProc != null && !_recvProc.HasExited)
            {
                StopRecvProcess();
                AppendLog("已停止接收服务。");
                return;
            }

            string cli = ResolveCliPath();
            if (!File.Exists(cli))
            {
                AppendLog("错误: 找不到 fd-cli.exe");
                return;
            }

            string saveDir = _txtSaveDir.Text.Trim();
            if (!Directory.Exists(saveDir)) Directory.CreateDirectory(saveDir);

            try
            {
                var psi = new ProcessStartInfo
                {
                    FileName = cli,
                    Arguments = string.Format("recv --save-dir \"{0}\"", saveDir),
                    UseShellExecute = false,
                    CreateNoWindow = true,
                    RedirectStandardOutput = true,
                    RedirectStandardError = true,
                    StandardOutputEncoding = Encoding.UTF8,
                    StandardErrorEncoding = Encoding.UTF8
                };
                _recvProc = new Process { StartInfo = psi, EnableRaisingEvents = true };
                _recvProc.OutputDataReceived += (s, e) => { if (e.Data != null) AppendLog("[recv] " + e.Data); };
                _recvProc.ErrorDataReceived += (s, e) => { if (e.Data != null) AppendLog("[recv!] " + e.Data); };
                _recvProc.Exited += (s, e) =>
                {
                    BeginInvoke((Action)(() =>
                    {
                        _btnRecv.Text = "启动接收";
                        AppendLog("接收进程已结束。");
                    }));
                };
                _recvProc.Start();
                _recvProc.BeginOutputReadLine();
                _recvProc.BeginErrorReadLine();
                _btnRecv.Text = "停止接收";
                AppendLog("已启动局域网 TLS 接收服务（端口 53318）...");
            }
            catch (Exception ex)
            {
                AppendLog("启动接收失败: " + ex.Message);
            }
        }

        private void StopRecvProcess()
        {
            try
            {
                if (_recvProc != null && !_recvProc.HasExited)
                {
                    _recvProc.Kill();
                }
            }
            catch { }
            _recvProc = null;
            if (IsHandleCreated)
            {
                BeginInvoke((Action)(() => _btnRecv.Text = "启动接收"));
            }
        }

        private void RunCliAsync(string args)
        {
            string cli = ResolveCliPath();
            if (!File.Exists(cli))
            {
                AppendLog("错误: 找不到 fd-cli.exe");
                return;
            }
            AppendLog("> fd-cli " + args);
            Task.Run(() =>
            {
                try
                {
                    var psi = new ProcessStartInfo
                    {
                        FileName = cli,
                        Arguments = args,
                        UseShellExecute = false,
                        CreateNoWindow = true,
                        RedirectStandardOutput = true,
                        RedirectStandardError = true,
                        StandardOutputEncoding = Encoding.UTF8,
                        StandardErrorEncoding = Encoding.UTF8
                    };
                    using (var p = Process.Start(psi))
                    {
                        string stdout = p.StandardOutput.ReadToEnd();
                        string stderr = p.StandardError.ReadToEnd();
                        p.WaitForExit();
                        if (!string.IsNullOrWhiteSpace(stdout)) AppendLog(stdout.TrimEnd());
                        if (!string.IsNullOrWhiteSpace(stderr)) AppendLog("[stderr] " + stderr.TrimEnd());
                    }
                }
                catch (Exception ex)
                {
                    AppendLog("执行失败: " + ex.Message);
                }
            });
        }

        private void AppendLog(string text)
        {
            if (InvokeRequired)
            {
                BeginInvoke((Action)(() => AppendLog(text)));
                return;
            }
            _txtLog.AppendText(string.Format("[{0:HH:mm:ss}] {1}\r\n", DateTime.Now, text));
        }

        [STAThread]
        public static void Main()
        {
            Application.EnableVisualStyles();
            Application.SetCompatibleTextRenderingDefault(false);
            Application.Run(new MainForm());
        }
    }
}
