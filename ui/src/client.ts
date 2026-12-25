import { base } from '$app/paths';
import { createClient } from '@connectrpc/connect';
import { createGrpcWebTransport } from '@connectrpc/connect-web';
import {limitStorageReads} from './readQueue';
import { Operations } from './gen/operations_pb';
export const client = createClient(Operations, createGrpcWebTransport({baseUrl: new URL(`${base}/`, location.origin).href,interceptors:[limitStorageReads()]}));
