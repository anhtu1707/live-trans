import { useMemo } from 'react';
import { rmsToDb } from '../services/format';

interface MeterProps {
  rms: number;
  peak: number;
}

const SEGMENTS = 18;

export function Meter({ rms, peak }: MeterProps) {
  const db = rmsToDb(rms);
  const normalized = Math.min(1, Math.max(0, (db + 60) / 60));
  const active = Math.round(normalized * SEGMENTS);
  const peakNormalized = Math.min(1, Math.max(0, (rmsToDb(peak) + 60) / 60));
  const peakIndex = useMemo(
    () => Math.min(SEGMENTS, Math.round(peakNormalized * SEGMENTS)),
    [peakNormalized],
  );
  return (
    <div className="meter-wrap" title={`Input level ${db.toFixed(0)} dBFS`}>
      <div className="meter-bars" aria-hidden="true">
        {Array.from({ length: SEGMENTS }, (_, index) => {
          const position = index + 1;
          const tone = position > SEGMENTS - 3 ? 'hot' : position > SEGMENTS - 7 ? 'warm' : 'cool';
          return (
            <span
              key={index}
              className={`meter-bar ${tone} ${position <= active ? 'active' : ''} ${
                position === peakIndex && active > 0 ? 'peak' : ''
              }`}
            />
          );
        })}
      </div>
      <span className="meter-readout">{db <= -89 ? '-inf' : `${db.toFixed(0)} dB`}</span>
    </div>
  );
}
