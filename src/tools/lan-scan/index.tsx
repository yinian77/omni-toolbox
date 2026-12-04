import { Network, RefreshCw, Search } from "lucide-react";
import { useState } from "react";

import {
  Alert,
  Badge,
  Button,
  CopyButton,
  EmptyState,
  Panel,
  PanelBody,
  PanelHead,
} from "@/components/ui";
import { call, isTauriRuntime, toMessage } from "@/lib/ipc";
import type { ToolModule } from "@/tools/types";

/** 与后端 network.rs 的 LanScanResult 对应 */
interface LanScanResult {
  localIp: string;
  subnet: string;
  devices: string[];
  scanned: number;
  elapsedMs: number;
}

function LanScanTool() {
  const [result, setResult] = useState<LanScanResult | null>(null);
  const [scanning, setScanning] = useState(false);
  const [error, setError] = useState<string | null>(null);

  const scan = async () => {
    setScanning(true);
    setError(null);
    try {
      setResult(await call<LanScanResult>("scan_lan_devices"));
    } catch (cause) {
      setError(toMessage(cause));
    } finally {
      setScanning(false);
    }
  };

  const devices = result?.devices ?? [];

  return (
    <div className="flex h-full min-h-0 flex-col gap-4">
      <Panel className="shrink-0">
        <PanelHead
          title="扫描控制"
          icon={<Network size={14} />}
          actions={
            <Badge variant={scanning ? "warning" : "default"}>
              {scanning ? "扫描中…" : "已就绪"}
            </Badge>
          }
        />
        <PanelBody>
          <div className="flex flex-wrap items-center gap-3">
            <Button
              variant="primary"
              icon={scanning ? <RefreshCw size={14} className="animate-spin" /> : <Search size={14} />}
              disabled={scanning}
              onClick={() => void scan()}
            >
              {scanning ? "正在扫描…" : result ? "重新扫描" : "开始扫描"}
            </Button>
            {result ? (
              <span className="text-sm text-fg-muted">
                本机 <span className="font-mono text-fg-soft">{result.localIp}</span>
                <span className="mx-2">·</span>
                网段 <span className="font-mono text-fg-soft">{result.subnet}</span>
                <span className="mx-2">·</span>
                探测 {result.scanned} 个地址，耗时 {(result.elapsedMs / 1000).toFixed(1)} 秒
              </span>
            ) : (
              <span className="text-sm text-fg-muted">扫描本机所在 /24 网段，通常需要几秒。</span>
            )}
          </div>

          {error ? (
            <Alert variant="error" className="mt-3">
              {error}
            </Alert>
          ) : null}

          <Alert variant="info" className="mt-3">
            只扫描本机真实网卡所在的 /24 网段（不含本机），并以系统 ARP 表中存在 MAC
            地址的设备为准，代理 / VPN 虚拟网卡产生的地址不会出现在列表中。
          </Alert>

          {!isTauriRuntime() ? (
            <Alert variant="warning" className="mt-3">
              扫描能力由 Rust 后端提供，请通过 <code>pnpm tauri:dev</code> 启动桌面端使用。
            </Alert>
          ) : null}
        </PanelBody>
      </Panel>

      <Panel className="min-h-0 flex-1">
        <PanelHead
          title="设备 IP 列表"
          icon={<Network size={14} />}
          actions={<Badge variant="brand">{devices.length}</Badge>}
        />
        <PanelBody flush>
          {devices.length > 0 ? (
            <div className="divide-y divide-line">
              {devices.map((ip) => (
                <div key={ip} className="flex items-center gap-3 px-4 py-2.5">
                  <span className="min-w-0 flex-1 font-mono text-sm text-fg">{ip}</span>
                  <CopyButton value={ip} label="复制 IP" iconOnly />
                </div>
              ))}
            </div>
          ) : (
            <EmptyState
              icon={<Network size={20} />}
              title={scanning ? "正在扫描…" : "暂无设备"}
              description={
                scanning
                  ? "正在探测网段内的地址，完成后会显示在线设备 IP。"
                  : "点击「开始扫描」探测本机所在网段的在线设备。"
              }
            />
          )}
        </PanelBody>
      </Panel>
    </div>
  );
}

export default {
  meta: {
    id: "lan-scan",
    name: "局域网设备扫描",
    description: "扫描本机所在网段的在线设备，列出探测到的 IP 地址",
    category: "system",
    icon: Network,
    keywords: ["lan", "局域网", "网络", "ip", "扫描", "搜索", "设备", "网段"],
    order: 21,
  },
  component: LanScanTool,
} satisfies ToolModule;
