import test from 'node:test';
import assert from 'node:assert/strict';
import {
  applyTranscriptEvent,
  applyTranscriptEvents,
  emptyTranscript,
  fromSnapshot,
} from '../src/services/transcript';
import type { Draft, Segment, TranscriptEvent } from '../src/types';

function segment(id: number, overrides: Partial<Segment> = {}): Segment {
  return {
    id,
    start: id - 1,
    end: id,
    source: `source ${id}`,
    sourceStatus: 'final',
    translation: '',
    translationStatus: 'pending',
    translationRevision: 1,
    latencyMs: null,
    provider: null,
    model: null,
    error: null,
    createdAtMs: 0,
    ...overrides,
  };
}

function draft(text: string, revision = 1): Draft {
  return {
    text,
    translation: '',
    translationStatus: 'debouncing',
    revision,
    error: null,
  };
}

test('segment events upsert by id and keep ascending order', () => {
  let state = emptyTranscript;
  state = applyTranscriptEvent(state, { kind: 'segment', segment: segment(2) });
  state = applyTranscriptEvent(state, { kind: 'segment', segment: segment(1) });
  assert.deepEqual(
    state.segments.map((item) => item.id),
    [1, 2],
  );
  state = applyTranscriptEvent(state, {
    kind: 'segment',
    segment: segment(2, {
      translation: 'dịch',
      translationStatus: 'done',
      latencyMs: 42,
    }),
  });
  assert.equal(state.segments.length, 2);
  assert.equal(state.segments[1]?.translation, 'dịch');
  assert.equal(state.segments[1]?.translationStatus, 'done');
});

test('draft events replace and clear the draft independently of segments', () => {
  let state = applyTranscriptEvent(emptyTranscript, {
    kind: 'segment',
    segment: segment(1),
  });
  state = applyTranscriptEvent(state, { kind: 'draft', draft: draft('hel') });
  assert.equal(state.draft?.text, 'hel');
  state = applyTranscriptEvent(state, { kind: 'draft', draft: draft('hello', 2) });
  assert.equal(state.draft?.text, 'hello');
  assert.equal(state.draft?.revision, 2);
  state = applyTranscriptEvent(state, { kind: 'draft', draft: null });
  assert.equal(state.draft, null);
  assert.equal(state.segments.length, 1);
});

test('reset clears segments and draft, eou is a no-op', () => {
  const state = fromSnapshot({
    segments: [segment(1), segment(2)],
    draft: draft('partial'),
  });
  assert.equal(state.segments.length, 2);
  const afterEou = applyTranscriptEvent(state, { kind: 'eou', at: 2.5 });
  assert.equal(afterEou, state);
  const reset = applyTranscriptEvent(afterEou, { kind: 'reset' });
  assert.deepEqual(reset, { segments: [], draft: null });
});

test('batched events apply in order and produce the same result', () => {
  const events: TranscriptEvent[] = [
    { kind: 'segment', segment: segment(1) },
    { kind: 'draft', draft: draft('xin') },
    { kind: 'draft', draft: draft('xin chào') },
    { kind: 'segment', segment: segment(1, { translation: 'hello', translationStatus: 'done' }) },
    { kind: 'draft', draft: null },
  ];
  const batched = applyTranscriptEvents(emptyTranscript, events);
  const sequential = events.reduce(applyTranscriptEvent, emptyTranscript);
  assert.deepEqual(batched, sequential);
  assert.equal(batched.segments[0]?.translation, 'hello');
  assert.equal(batched.draft, null);
});
