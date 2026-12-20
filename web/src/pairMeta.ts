export interface PairMeta {
  readonly pair: string;
  readonly ticker: string;
  readonly name: string;
  readonly networks: readonly ('solana' | 'arbitrum')[];
  readonly color: string;
}

export const PAIR_CATALOG = [
  { pair: 'CBBTC-USDT', ticker: 'CBBTC', name: 'Bitcoin (Solana)', networks: ['solana'], color: '#f7931a' },
  { pair: 'NVDAX-USDT', ticker: 'NVDAX', name: 'NVIDIA', networks: ['solana'], color: '#76b900' },
  { pair: 'SPCX-USDT', ticker: 'SPCX', name: 'SpaceX', networks: ['solana'], color: '#6d5bd0' },
  { pair: 'ANT-USDT', ticker: 'ANT', name: 'Anthropic', networks: ['solana'], color: '#c2683a' },
  { pair: 'SOL-USDT', ticker: 'SOL', name: 'Solana', networks: ['solana', 'arbitrum'], color: '#0f766e' },
  { pair: 'AAPLX-USDT', ticker: 'AAPLx', name: 'Apple', networks: ['solana'], color: '#6b7280' },
  { pair: 'MSFTX-USDT', ticker: 'MSFTx', name: 'Microsoft', networks: ['solana'], color: '#2563eb' },
  { pair: 'TSLAX-USDT', ticker: 'TSLAx', name: 'Tesla', networks: ['solana'], color: '#dc2626' },
  { pair: 'GOOGLX-USDT', ticker: 'GOOGLx', name: 'Alphabet', networks: ['solana'], color: '#4285f4' },
  { pair: 'AMZNX-USDT', ticker: 'AMZNx', name: 'Amazon', networks: ['solana'], color: '#f59e0b' },
  { pair: 'METAX-USDT', ticker: 'METAx', name: 'Meta', networks: ['solana'], color: '#2563eb' },
  { pair: 'SPYX-USDT', ticker: 'SPYx', name: 'S&P 500', networks: ['solana'], color: '#0b6b55' },
  { pair: 'QQQX-USDT', ticker: 'QQQx', name: 'Nasdaq', networks: ['solana'], color: '#0b6b55' },
  { pair: 'COINX-USDT', ticker: 'COINx', name: 'Coinbase', networks: ['solana'], color: '#2563eb' },
  { pair: 'MSTRX-USDT', ticker: 'MSTRx', name: 'MicroStrategy', networks: ['solana'], color: '#7c3aed' },
  { pair: 'GLDX-USDT', ticker: 'GLDx', name: 'Gold', networks: ['solana'], color: '#b45309' },
  { pair: 'CRCLX-USDT', ticker: 'CRCLx', name: 'Circle', networks: ['solana'], color: '#2563eb' },
  { pair: 'ETH-USDT', ticker: 'ETH', name: 'Ethereum', networks: ['arbitrum'], color: '#4c6fff' },
  { pair: 'BTC-USDT', ticker: 'BTC', name: 'Bitcoin', networks: ['arbitrum'], color: '#f7931a' },
  { pair: 'ARB-USDT', ticker: 'ARB', name: 'Arbitrum', networks: ['arbitrum'], color: '#2d7ff9' },
  { pair: 'LINK-USDT', ticker: 'LINK', name: 'Chainlink', networks: ['arbitrum'], color: '#375bd2' }
] as const satisfies readonly PairMeta[];

export type CatalogPair = (typeof PAIR_CATALOG)[number]['pair'];

export function networkKind(network?: string | null): 'solana' | 'arbitrum' {
  return String(network ?? '').toLowerCase().includes('solana') ? 'solana' : 'arbitrum';
}

export function pairsForNetwork(network?: string | null): readonly PairMeta[] {
  const kind = networkKind(network);
  return PAIR_CATALOG.filter((m) =>
    (m.networks as readonly ('solana' | 'arbitrum')[]).includes(kind)
  );
}
