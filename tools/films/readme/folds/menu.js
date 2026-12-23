// The menu of the icon in the tray, as Windows shows it. Its first line brings the window back.
// wide only
{
  const w = 232, L = ["Show BoltTorrent", "Mini window", "Add torrent…", "", "Pause all", "Quiet mode", "", "Quit"]; let h = 10; for (const s of L) h += s ? 28 : 9;
  film2({ title: "The menu in the tray: Show BoltTorrent, Mini window, Add torrent, Pause all, Quiet mode, Quit", u: w, h, dur: 2, calm: 1, draw(g) { card(g, 0, 0, w, h, 10, NIGHT ? "#2c2d33" : "#ffffff", C.line2); let y = 5; for (const s of L) { if (!s) { g.fillStyle = C.line2; g.fillRect(10, y + 4, w - 20, 1); y += 9; continue; } if (y === 5) rr(g, 5, y, w - 10, 28, 6, NIGHT ? "#3f4048" : C.up); say(g, s, 18, y + 18.6, 13, C.text, { w: y === 5 ? 600 : 500 }); y += 28; } } });
}
