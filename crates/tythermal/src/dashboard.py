import datetime as dt
import os
from pathlib import Path
import signal
import subprocess
import sys
import time
import tkinter as tk
from tkinter import filedialog, messagebox, ttk

import psutil

state = Path(sys.argv[1])
limit = float(sys.argv[2])
root = tk.Tk()
root.title("CPU temperature and processes")
date = tk.StringVar(value=dt.datetime.now(dt.timezone.utc).date().isoformat())
dates = ttk.Combobox(root, textvariable=date, state="readonly")
dates.pack(anchor="w")
graph = tk.Canvas(root, width=700, height=190, background="white")
graph.pack(fill="x")


def draw(*_):
    graph.delete("all")
    samples = []
    path = state / (date.get() + ".csv")
    if path.is_file():
        for line in path.read_text().splitlines():
            try:
                stamp, temp = line.split(",")
                samples.append((int(stamp), float(temp)))
            except ValueError:
                continue
    if not samples:
        graph.create_text(100, 80, text="No temperature samples")
        return
    first, last = samples[0][0], samples[-1][0]
    width = graph.winfo_width() - 55
    high = max(1, limit, max(t for _, t in samples)) + 5
    y = lambda t: 150 - 140 * t / high
    graph.create_text(23, y(limit), text=f"{limit:g} °C")
    graph.create_line(48, y(limit), width + 48, y(limit), fill="red", dash=(4, 4))
    segment = []
    previous = None

    def plot():
        if len(segment) >= 4:
            graph.create_line(*segment, fill="#2675aa")
        elif segment:
            x, h = segment
            graph.create_oval(x-1, h-1, x+1, h+1, fill="#2675aa")
        segment.clear()

    for stamp, temp in samples:
        x = 48 + width * (stamp - first) / max(last - first, 1)
        if previous is not None and not 0 <= stamp - previous <= 15:
            plot()
        segment.extend((x, y(temp)))
        previous = stamp
    plot()
    graph.create_text(width + 48, 12, text=f"Last: {samples[-1][1]:.1f} °C", anchor="e")
    for stamp, x, anchor in [(first, 48, "w"), (last, width + 48, "e")]:
        label = dt.datetime.fromtimestamp(stamp, dt.timezone.utc).strftime("%H:%M UTC")
        graph.create_text(x, 174, text=label, anchor=anchor)


def refresh_graph():
    dates["values"] = sorted((p.stem for p in state.glob("*.csv")), reverse=True)
    draw()
    root.after(5000, refresh_graph)


dates.bind("<<ComboboxSelected>>", draw)
table = ttk.Treeview(root, columns=("pid", "cpu", "name"), show="headings", selectmode="browse")
for col, label in zip(table["columns"], ("PID", "CPU %", "Process")):
    table.heading(col, text=label)
table.pack(fill="both", expand=True)
processes = {}


def refresh_processes():
    rows = []
    for proc in psutil.process_iter():
        try:
            rows.append((proc.cpu_percent(), proc.pid, proc.create_time(), proc.name(), proc))
        except (psutil.NoSuchProcess, psutil.AccessDenied):
            continue
    selection = table.selection()
    table.delete(*table.get_children())
    processes.clear()
    for cpu, pid, birth, name, proc in sorted(rows, reverse=True)[:20]:
        key = f"{pid}:{birth}"
        processes[key] = proc
        table.insert("", "end", iid=key, values=(pid, f"{cpu:.1f}", name))
    if selection and selection[0] in processes:
        table.selection_set(selection[0])
    root.after(2000, refresh_processes)


def act(terminate):
    selected = table.selection()
    if not selected:
        return
    proc = processes[selected[0]]
    pid = str(proc.pid)
    try:
        fd = os.pidfd_open(proc.pid)
        try:
            if not proc.is_running():
                raise ProcessLookupError("The selected process has exited.")
            if terminate:
                if messagebox.askyesno("Terminate process", f"Send SIGTERM to {proc.name()} (PID {pid})?"):
                    signal.pidfd_send_signal(fd, signal.SIGTERM)
                return
            outputs = [subprocess.check_output(cmd) for cmd in (
                ["ps", "-p", pid, "-o", "pid,ppid,etime,time,pcpu,args"],
                ["pstree", "-sp", pid],
            )]
            if not proc.is_running():
                raise ProcessLookupError("The selected process exited during capture.")
        finally:
            os.close(fd)
        path = filedialog.asksaveasfilename(initialfile=f"process-{pid}-{int(time.time())}.txt")
        if path:
            Path(path).write_bytes(f"pid={pid}\n".encode() + b"\n".join(outputs))
    except (OSError, psutil.Error, subprocess.SubprocessError) as error:
        messagebox.showerror("Process action failed", str(error))


buttons = ttk.Frame(root)
buttons.pack(anchor="e")
ttk.Button(buttons, text="Save report…", command=lambda: act(False)).pack(side="left")
ttk.Button(buttons, text="Terminate…", command=lambda: act(True)).pack(side="left")
root.after_idle(refresh_graph)
refresh_processes()
root.mainloop()
