import { test, expect } from '@playwright/test';
import { create, toBinary, fromBinary } from '@bufbuild/protobuf';
import { EmptySchema, SnapshotSchema, RecordPageSchema, RecordQuerySchema, RecordKind, Lifecycle } from '../src/gen/operations_pb';

function grpc(bytes: Uint8Array) {
  const header = Buffer.alloc(5); header.writeUInt32BE(bytes.length, 1);
  const trailer = Buffer.from('grpc-status: 0\r\n');
  const end = Buffer.alloc(5); end[0] = 128; end.writeUInt32BE(trailer.length, 1);
  return Buffer.concat([header, bytes, end, trailer]);
}

test('handset inbox shows accepted and rejected submissions with outgoing correlation', async ({ page }) => {
  await page.route('**/iden.operations.v1.Operations/**', async route => {
    const method = route.request().url().split('/').at(-1);
    const body = method === 'ListRecords' && fromBinary(RecordQuerySchema, route.request().postDataBuffer()!.subarray(5)).kind === RecordKind.INCOMING_SMS
      ? toBinary(RecordPageSchema, create(RecordPageSchema, { incomingSms: [
          { id: 1n, senderImsi: '316010123450001', destination: '1002', text: 'handset hello', detail: 'Accepted and queued for local handset delivery', forwardedSmsId: 42n },
          { id: 2n, senderImsi: '316010123450001', destination: '9999', text: 'rejected hello', detail: 'Destination has no configured local number route', rpCause: 1 },
        ] }))
      : method === 'GetSnapshot' || method === 'Watch'
        ? toBinary(SnapshotSchema, create(SnapshotSchema, { lifecycle: Lifecycle.STOPPED }))
        : toBinary(EmptySchema, create(EmptySchema));
    await route.fulfill({ status: 200, contentType: 'application/grpc-web+proto', body: grpc(body) });
  });
  await page.goto('./sms');
  const accepted = page.locator('tbody tr').filter({ hasText: 'handset hello' });
  await expect(accepted).toContainText('Outgoing SMS #42');
  await expect(accepted).not.toContainText('RP-ERROR');
  await expect(page.locator('tbody tr').filter({ hasText: 'rejected hello' })).toContainText('RP-ERROR 1');
  await page.reload();
  await expect(accepted).toHaveCount(1);
  await page.getByLabel('Filter direction',{exact:true}).selectOption('incoming');
  await page.getByRole('button',{name:'Apply filters',exact:true}).click();
  await expect(page).toHaveURL(/direction=incoming/);
  await expect(page.getByRole('columnheader',{name:'ID / recipient',exact:true})).toHaveCount(0);
  await expect(accepted).toHaveCount(1);
});
