import { RefreshCw } from "lucide-react";
import { useCallback, useEffect, useState } from "react";

import { IconButton } from "../../components/controls";
import { api } from "../../lib/api";
import type { DeviceInfo } from "../../lib/types";
import { updateSettings, useSetting } from "../../state/settings";
import { toastError } from "../../state/ui";
import { Equaliser } from "./Equaliser";
import { ChoiceRow, Group, Row, SliderRow, SwitchRow } from "./parts";

export function Playback() {
  const crossfade = useSetting("crossfade");
  return (
    <>
      <Group title="Sound">
        <OutputDevice />
        <SliderRow
          setting="crossfade"
          title="Crossfade"
          text="Blend the end of each song into the next one."
          min={0}
          max={12}
          step={1}
          format={(v) => (v === 0 ? "Off" : `${v} s`)}
        />
        <SwitchRow
          setting="gapless"
          title="Gapless playback"
          text={
            crossfade > 0
              ? "Crossfade is on, so songs already run into each other."
              : "Play songs back to back without silence, as on live albums."
          }
        />
      </Group>
      <Group title="Equaliser">
        <Equaliser />
      </Group>
      <Group title="When Audify starts">
        <SwitchRow setting="rememberVolume" title="Keep the last volume" />
        <DefaultVolume />
        <ChoiceRow
          setting="defaultShuffle"
          title="Shuffle"
          options={[
            { value: "remember", label: "As I left it" },
            { value: "on", label: "On" },
            { value: "off", label: "Off" },
          ]}
        />
        <ChoiceRow
          setting="defaultRepeat"
          title="Repeat"
          options={[
            { value: "remember", label: "As I left it" },
            { value: "off", label: "Off" },
            { value: "all", label: "Repeat all" },
            { value: "one", label: "Repeat one song" },
          ]}
        />
        <SwitchRow
          setting="rememberPosition"
          title="Remember the position"
          text="Return to the exact spot in the last song."
        />
        <SwitchRow setting="resumeOnLaunch" title="Start playing right away" />
      </Group>
      <Group title="Queue">
        <SwitchRow
          setting="autoContinue"
          title="Continue with the next song"
          text="When off, playback pauses at the end of each song."
        />
      </Group>
    </>
  );
}

function DefaultVolume() {
  if (useSetting("rememberVolume")) return null;
  return (
    <SliderRow
      setting="defaultVolume"
      title="Starting volume"
      min={0}
      max={1}
      step={0.05}
      format={(v) => `${Math.round(v * 100)}%`}
    />
  );
}

function OutputDevice() {
  const selected = useSetting("outputDevice");
  const [devices, setDevices] = useState<DeviceInfo[]>([]);
  const load = useCallback(() => {
    api.outputDevices().then(setDevices, toastError);
  }, []);
  useEffect(load, [load]);
  const missing = selected !== null && devices.length > 0 && !devices.some((d) => d.id === selected);
  const standard = devices.find((d) => d.isDefault);
  return (
    <Row
      title="Output device"
      text={missing ? "The chosen device is not connected, so the Windows default is used." : undefined}
    >
      <select
        className="select"
        aria-label="Output device"
        value={selected ?? ""}
        onChange={(event) => updateSettings({ outputDevice: event.target.value || null })}
      >
        <option value="">Windows default{standard ? ` (${standard.name})` : ""}</option>
        {devices.map((device) => (
          <option key={device.id} value={device.id}>
            {device.name}
          </option>
        ))}
        {missing && <option value={selected}>Not connected</option>}
      </select>
      <IconButton icon={RefreshCw} size={16} label="Look for devices again" onClick={load} />
    </Row>
  );
}
