import type {
  Draft,
  Segment,
  TranscriptEvent,
  TranscriptSnapshot,
} from '../types';

export interface TranscriptState {
  segments: Segment[];
  draft: Draft | null;
}

export const emptyTranscript: TranscriptState = {
  segments: [],
  draft: null,
};

export function fromSnapshot(snapshot: TranscriptSnapshot): TranscriptState {
  return {
    segments: [...snapshot.segments].sort((a, b) => a.id - b.id),
    draft: snapshot.draft,
  };
}

export function applyTranscriptEvent(
  state: TranscriptState,
  event: TranscriptEvent,
): TranscriptState {
  switch (event.kind) {
    case 'reset':
      return { segments: [], draft: null };
    case 'draft':
      return { ...state, draft: event.draft };
    case 'eou':
      return state;
    case 'segment': {
      const incoming = event.segment;
      const existingIndex = state.segments.findIndex((s) => s.id === incoming.id);
      if (existingIndex === -1) {
        const next = [...state.segments, incoming];
        next.sort((a, b) => a.id - b.id);
        return { ...state, segments: next };
      }
      if (state.segments[existingIndex] === incoming) {
        return state;
      }
      const next = state.segments.slice();
      next[existingIndex] = incoming;
      return { ...state, segments: next };
    }
    default:
      return state;
  }
}

export function applyTranscriptEvents(
  state: TranscriptState,
  events: TranscriptEvent[],
): TranscriptState {
  return events.reduce(applyTranscriptEvent, state);
}
