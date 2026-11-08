import { privateKeyToAccount, type PrivateKeyAccount } from 'viem/accounts';
import { parseTransaction, keccak256, recoverTransactionAddress } from 'viem';
import type { Address } from '../chain/types.js';
import type { TxRequest } from '../uniswap/encode.js';

export interface SignParams {
  readonly chainId: number;
  readonly nonce: number;
  readonly gas: bigint;
  readonly maxFeePerGas: bigint;
  readonly maxPriorityFeePerGas: bigint;
}

export interface SignedPayload {
  readonly hash: string;
  readonly raw: string;
  readonly from: Address;
}

export interface Signer {
  readonly address: Address;
  sign(tx: TxRequest, p: SignParams): Promise<SignedPayload>;
  /** Xác minh: khôi phục địa chỉ người gửi từ raw transaction. */
  recover(raw: string): Promise<Address>;
}

/** Bất biến §129: sau khi ký KHÔNG được sửa giao dịch; chỉ được xác minh. */
function assertFieldsUnchanged(raw: string, tx: TxRequest, p: SignParams): void {
  const parsed = parseTransaction(raw as `0x${string}`);
  const problems: string[] = [];
  if ((parsed.to ?? '').toLowerCase() !== tx.to.toLowerCase()) problems.push(`to ${parsed.to}`);
  if ((parsed.data ?? '0x').toLowerCase() !== tx.data.toLowerCase()) problems.push('data đã đổi');
  if ((parsed.value ?? 0n) !== tx.value) problems.push(`value ${parsed.value}`);
  if (parsed.chainId !== p.chainId) problems.push(`chainId ${parsed.chainId}`);
  if (parsed.nonce !== p.nonce) problems.push(`nonce ${parsed.nonce}`);
  if (problems.length > 0) throw new Error(`§129: giao dịch đã ký không khớp ý định: ${problems.join(', ')}`);
}

/**
 * Ký bằng khoá riêng trong .env. Khoá KHÔNG BAO GIỜ được ghi log (chỉ địa chỉ dẫn xuất).
 * Hàm này không chạm mạng: ký hoàn toàn cục bộ.
 */
export function makeSigner(privateKey: string): Signer {
  let account: PrivateKeyAccount;
  try {
    account = privateKeyToAccount(privateKey as `0x${string}`);
  } catch {
    throw new Error('BAD_PRIVATE_KEY: khoá không dẫn xuất được tài khoản secp256k1');
  }

  return {
    address: account.address as Address,
    async sign(tx: TxRequest, p: SignParams): Promise<SignedPayload> {
      const raw = await account.signTransaction({
        to: tx.to,
        data: tx.data,
        value: tx.value,
        chainId: p.chainId,
        nonce: p.nonce,
        gas: p.gas,
        maxFeePerGas: p.maxFeePerGas,
        maxPriorityFeePerGas: p.maxPriorityFeePerGas,
        type: 'eip1559'
      });
      assertFieldsUnchanged(raw, tx, p);
      return { hash: keccak256(raw), raw, from: account.address as Address };
    },
    async recover(raw: string): Promise<Address> {
      const serialized = raw as unknown as Parameters<typeof recoverTransactionAddress>[0]['serializedTransaction'];
      return (await recoverTransactionAddress({ serializedTransaction: serialized })) as Address;
    }
  };
}
