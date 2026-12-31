import test from 'node:test';
import assert from 'node:assert/strict';
import { clamp, formatClock, formatElapsed, percent, rmsToDb } from '../src/services/format';

test('formatClock renders compact mm:ss and hh:mm:ss', () => {
  assert.equal(formatClock(0), '00:00');
  assert.equal(formatClock(65.9), '01:05');
  assert.equal(formatClock(3661), '01:01:01');
  assert.equal(formatClock(-3), '00:00');
  assert.equal(formatClock(Number.NaN), '00:00');
});

test('formatElapsed matches formatClock', () => {
  assert.equal(formatElapsed(3599), '59:59');
  assert.equal(formatElapsed(3600), '01:00:00');
});

test('rmsToDb maps silence and levels safely', () => {
  assert.equal(rmsToDb(0), -90);
  assert.equal(rmsToDb(0.000001), -90);
  assert.ok(Math.abs(rmsToDb(1) - 0) < 1e-6);
  assert.ok(Math.abs(rmsToDb(0.5) - -6.0206) < 0.01);
  assert.ok(rmsToDb(0.00001) >= -90);
});

test('clamp and percent format numeric UI values', () => {
  assert.equal(clamp(120, 0, 100), 100);
  assert.equal(clamp(-5, 0, 100), 0);
  assert.equal(percent(0.725), '73%');
  assert.equal(percent(0.5, 1), '50.0%');
});
