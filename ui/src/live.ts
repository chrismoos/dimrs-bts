import { create, fromBinary, toBinary } from '@bufbuild/protobuf';
import { live } from './live.remote';
import {
  ConsoleInputSchema,
  ConsoleUpdateSchema,
  type ConsoleInput,
  type ConsoleUpdate,
  type DispatchAudioRequest,
  type ListenDispatchRequest,
} from './gen/operations_pb';

let connection: ReturnType<typeof live.connect> | undefined;
const listeners = new Set<(event: ConsoleUpdate['update']) => void>();

export function connectConsole() {
  const link = live.connect();
  connection = link;
  const unsubscribe = link.on(bytes => {
    const event = fromBinary(ConsoleUpdateSchema, bytes).update;
    for (const listener of listeners) listener(event);
  });
  return {
    link,
    close() {
      unsubscribe();
      link.close();
      if (link === connection) connection = undefined;
    },
  };
}

export function onConsoleUpdate(listener: (event: ConsoleUpdate['update']) => void) {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

function send(request: ConsoleInput['request']) {
  if (!connection?.connected) throw new Error('Console connection unavailable');
  connection.send(toBinary(ConsoleInputSchema, create(ConsoleInputSchema, { request })));
}

export function listenToDispatch(
  request: ListenDispatchRequest,
  listener: (event: ConsoleUpdate['update']) => void,
) {
  send({ case: 'listen', value: request });
  const unsubscribe = onConsoleUpdate(listener);
  return () => {
    unsubscribe();
    if (connection?.connected) send({ case: 'stopListening', value: { $typeName: 'iden.operations.v1.Empty' } });
  };
}

export function uploadDispatchAudio(request: DispatchAudioRequest, signal: AbortSignal, timeoutMs: number) {
  return new Promise<void>((resolve, reject) => {
    const unsubscribe = onConsoleUpdate(event => {
      if (event.case !== 'upload' || event.value.dispatchId !== request.dispatchId ||
          event.value.sequence !== request.sequence) return;
      finish(event.value.error === undefined ? undefined : new Error(event.value.error));
    });
    const timer = setTimeout(() => finish(new Error('Audio upload timed out')), timeoutMs);
    const abort = () => finish(signal.reason ?? new Error('Audio upload canceled'));

    function finish(error?: unknown) {
      clearTimeout(timer);
      signal.removeEventListener('abort', abort);
      unsubscribe();
      if (error === undefined) resolve();
      else reject(error);
    }

    signal.addEventListener('abort', abort, { once: true });
    if (signal.aborted) {
      abort();
      return;
    }
    try { send({ case: 'audio', value: request }); }
    catch (error) { finish(error); }
  });
}
