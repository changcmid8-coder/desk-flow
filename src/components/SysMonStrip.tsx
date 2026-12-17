import React, { useEffect, useState } from 'react';
import { invoke } from '@tauri-apps/api/core';
import { Cpu, Gauge, HardDrive, MemoryStick } from 'lucide-react';
import { SystemMetrics } from '../types';

interface SysMonStripProps {
  onOpenDrive: (mountPath: string) => void;
}

function getMeterColor(pct: number): string {
  if (pct >= 85) return '#f87171';
  if (pct >= 65) return '#fbbf24';
  return '#38bdf8';
}

export const SysMonStrip: React.FC<SysMonStripProps> = ({ onOpenDrive }) => {
  const [metrics, setMetrics] = useState<SystemMetrics | null>(null);

  useEffect(() => {
    let active = true;
    const poll = async () => {
      try {
        const m = await invoke<SystemMetrics>('get_system_metrics');
        if (active) setMetrics(m);
      } catch {
        // ignore transient error
      }
    };
    poll();
    const timer = window.setInterval(poll, 2500);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, []);

  if (!metrics) return null;

  const cpuColor = getMeterColor(metrics.cpu_pct);
  const gpuColor = getMeterColor(metrics.gpu.usage_pct);
  const memColor = getMeterColor(metrics.mem_pct);

  return (
    <div className="sysmon-strip">
      {/* CPU */}
      <div className="sysmon-item" title={`CPU 使用率 ${metrics.cpu_pct.toFixed(0)}%`}>
        <Cpu size={13} color={cpuColor} />
        <span className="sysmon-label">CPU</span>
        <div className="sysmon-bar">
          <div
            className="sysmon-bar-fill"
            style={{
              width: `${Math.min(100, metrics.cpu_pct)}%`,
              background: cpuColor,
            }}
          />
        </div>
        <span className="sysmon-val" style={{ color: cpuColor }}>
          {Math.round(metrics.cpu_pct)}%
        </span>
      </div>

      {/* GPU */}
      <div
        className="sysmon-item"
        title={
          metrics.gpu.available
            ? `${metrics.gpu.name}${
                metrics.gpu.vram_used_mb != null && metrics.gpu.vram_total_mb != null
                  ? ` · 显存 ${Math.round(metrics.gpu.vram_used_mb)} / ${Math.round(metrics.gpu.vram_total_mb)} MB`
                  : ''
              }`
            : '未检测到可用 GPU 计数器'
        }
      >
        <Gauge size={13} color={metrics.gpu.available ? gpuColor : '#64748b'} />
        <span className="sysmon-label">GPU</span>
        <div className="sysmon-bar">
          <div
            className="sysmon-bar-fill"
            style={{
              width: `${metrics.gpu.available ? Math.min(100, metrics.gpu.usage_pct) : 0}%`,
              background: gpuColor,
            }}
          />
        </div>
        <span
          className="sysmon-val"
          style={{ color: metrics.gpu.available ? gpuColor : '#64748b' }}
        >
          {metrics.gpu.available ? `${Math.round(metrics.gpu.usage_pct)}%` : '--'}
        </span>
        {metrics.gpu.temp_c != null && (
          <span className="sysmon-sub">{Math.round(metrics.gpu.temp_c)}°C</span>
        )}
      </div>

      {/* RAM */}
      <div
        className="sysmon-item"
        title={`内存 ${metrics.mem_used_gb} GB / ${metrics.mem_total_gb} GB`}
      >
        <MemoryStick size={13} color={memColor} />
        <span className="sysmon-label">内存</span>
        <div className="sysmon-bar">
          <div
            className="sysmon-bar-fill"
            style={{
              width: `${Math.min(100, metrics.mem_pct)}%`,
              background: memColor,
            }}
          />
        </div>
        <span className="sysmon-val" style={{ color: memColor }}>
          {Math.round(metrics.mem_pct)}%
        </span>
      </div>

      {/* Disks (click any drive to jump straight into Explorer!) */}
      <div className="sysmon-disks">
        {metrics.disks.map((d) => {
          const dc = getMeterColor(d.usage_pct);
          return (
            <button
              key={d.mount}
              className="sysmon-item sysmon-disk-btn"
              onClick={() => onOpenDrive(`${d.mount}\\`)}
              title={`${d.mount} 已用 ${d.used_gb} GB / 共 ${d.total_gb} GB（剩余 ${d.free_gb} GB）\n点击直达该磁盘`}
            >
              <HardDrive size={12} color={dc} />
              <span className="sysmon-label">{d.mount}</span>
              <div className="sysmon-bar small">
                <div
                  className="sysmon-bar-fill"
                  style={{
                    width: `${Math.min(100, d.usage_pct)}%`,
                    background: dc,
                  }}
                />
              </div>
              <span className="sysmon-sub">余 {d.free_gb}G</span>
            </button>
          );
        })}
      </div>
    </div>
  );
};
