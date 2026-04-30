import * as anchor from "@coral-xyz/anchor";
import { AnchorProvider, BN, Program, Wallet, utils } from "@coral-xyz/anchor";
import {
  Connection,
  Finality,
  Keypair,
  PublicKey,
  SystemProgram,
  Transaction,
  TransactionInstruction,
  VersionedTransactionResponse,
  sendAndConfirmTransaction,
} from "@solana/web3.js";
import {
  ExtensionType,
  TOKEN_2022_PROGRAM_ID,
  createAssociatedTokenAccountInstruction,
  createInitializeMetadataPointerInstruction,
  createInitializeMintInstruction,
  createInitializePermanentDelegateInstruction,
  createInitializeTransferHookInstruction,
  getAccount,
  getAssociatedTokenAddressSync,
  getMintLen,
} from "@solana/spl-token";
import * as fs from "fs";
import * as os from "os";
import * as path from "path";

import idl from "../target/idl/wallet_pattern.json";
import type { WalletPattern } from "../target/types/wallet_pattern";

export const SEED = "authority";
export const DECIMALS = 9;
export const PROGRAM_ID = new PublicKey(
  "HNPgj4ZZFRiUmuPdJS4pDjs33gKirPsDU85VXUSmzNrW",
);

export type TestContext = {
  connection: Connection;
  provider: AnchorProvider;
  program: Program<WalletPattern>;
  admin: Keypair;
};

/**
 * Loads the admin keypair from ~/.config/solana/id.json. The on-chain program
 * hardcodes this address (`AHYic5...Zc9C`) as the only allowed initializer, so
 * the local validator must be funded with this keypair.
 */
export function loadAdminKeypair(): Keypair {
  const keyPath = path.join(os.homedir(), ".config", "solana", "id.json");
  const raw = fs.readFileSync(keyPath, "utf-8");
  const bytes = Uint8Array.from(JSON.parse(raw));
  return Keypair.fromSecretKey(bytes);
}

export async function setup(): Promise<TestContext> {
  const connection = new Connection("http://127.0.0.1:8899", "confirmed");
  const admin = loadAdminKeypair();
  const wallet = new Wallet(admin);
  const provider = new AnchorProvider(connection, wallet, {
    commitment: "confirmed",
  });
  anchor.setProvider(provider);

  const program = new Program<WalletPattern>(idl as WalletPattern, provider);

  await ensureFunded(connection, admin.publicKey, 10_000_000_000);

  return { connection, provider, program, admin };
}

export async function ensureFunded(
  connection: Connection,
  pubkey: PublicKey,
  minLamports: number,
): Promise<void> {
  const balance = await connection.getBalance(pubkey);
  if (balance >= minLamports) return;
  const sig = await connection.requestAirdrop(pubkey, minLamports - balance);
  await connection.confirmTransaction(sig, "confirmed");
}

export function deriveAuthorityPda(mint: PublicKey): PublicKey {
  const [pda] = PublicKey.findProgramAddressSync(
    [Buffer.from(SEED), mint.toBuffer()],
    PROGRAM_ID,
  );
  return pda;
}

/**
 * Creates a Token-2022 mint with the same three extensions the program checks
 * for: TransferHook, PermanentDelegate, MetadataPointer. All extension
 * authorities and the mint/freeze authority are the program's authority PDA.
 */
export async function createToken2022Mint(
  connection: Connection,
  payer: Keypair,
  mint: Keypair,
  authorityPda: PublicKey,
): Promise<void> {
  const extensions = [
    ExtensionType.TransferHook,
    ExtensionType.PermanentDelegate,
    ExtensionType.MetadataPointer,
  ];
  const space = getMintLen(extensions);
  const lamports = await connection.getMinimumBalanceForRentExemption(space);

  const ixs: TransactionInstruction[] = [
    SystemProgram.createAccount({
      fromPubkey: payer.publicKey,
      newAccountPubkey: mint.publicKey,
      space,
      lamports,
      programId: TOKEN_2022_PROGRAM_ID,
    }),
    createInitializeTransferHookInstruction(
      mint.publicKey,
      authorityPda,
      PROGRAM_ID,
      TOKEN_2022_PROGRAM_ID,
    ),
    createInitializePermanentDelegateInstruction(
      mint.publicKey,
      authorityPda,
      TOKEN_2022_PROGRAM_ID,
    ),
    createInitializeMetadataPointerInstruction(
      mint.publicKey,
      authorityPda,
      mint.publicKey,
      TOKEN_2022_PROGRAM_ID,
    ),
    createInitializeMintInstruction(
      mint.publicKey,
      DECIMALS,
      authorityPda,
      authorityPda,
      TOKEN_2022_PROGRAM_ID,
    ),
  ];

  const tx = new Transaction().add(...ixs);
  await sendAndConfirmTransaction(connection, tx, [payer, mint], {
    commitment: "confirmed",
  });
}

/**
 * Client-side mint creation followed by the on-chain `initialize` instruction.
 * Returns the derived authority PDA.
 */
export async function initializeProgram(
  ctx: TestContext,
  mint: Keypair,
  authority: PublicKey,
): Promise<PublicKey> {
  const authorityPda = deriveAuthorityPda(mint.publicKey);

  await createToken2022Mint(ctx.connection, ctx.admin, mint, authorityPda);

  await ctx.program.methods
    .initialize()
    .accountsPartial({
      admin: ctx.admin.publicKey,
      authority,
      authorityAccount: authorityPda,
      mint: mint.publicKey,
      systemProgram: SystemProgram.programId,
      tokenProgram: TOKEN_2022_PROGRAM_ID,
    })
    .signers([ctx.admin])
    .rpc({ commitment: "confirmed" });

  return authorityPda;
}

export async function createAta(
  connection: Connection,
  payer: Keypair,
  wallet: PublicKey,
  mint: PublicKey,
): Promise<PublicKey> {
  const ata = getAssociatedTokenAddressSync(
    mint,
    wallet,
    false,
    TOKEN_2022_PROGRAM_ID,
  );
  const ix = createAssociatedTokenAccountInstruction(
    payer.publicKey,
    ata,
    wallet,
    mint,
    TOKEN_2022_PROGRAM_ID,
  );
  const tx = new Transaction().add(ix);
  await sendAndConfirmTransaction(connection, tx, [payer], {
    commitment: "confirmed",
  });
  return ata;
}

export async function tokenAccountAmount(
  connection: Connection,
  tokenAccount: PublicKey,
): Promise<bigint> {
  const acc = await getAccount(
    connection,
    tokenAccount,
    "confirmed",
    TOKEN_2022_PROGRAM_ID,
  );
  return acc.amount;
}

export function toBaseUnits(whole: number): BN {
  return new BN(whole).mul(new BN(10).pow(new BN(DECIMALS)));
}

/**
 * Decode all `emit_cpi!`-style events for `program` from a confirmed tx.
 *
 * Unlike `emit!`, which writes a `Program data:` log line that
 * `program.addEventListener` / `EventParser` can scan, `emit_cpi!`
 * self-CPIs into the program with the event payload as the CPI's
 * instruction data. So we walk `meta.innerInstructions`, keep the inner
 * ixs whose programId is `program`, strip the 8-byte event-IX tag that
 * routes to Anchor's hidden event handler, and feed the remainder
 * (`event_discriminator || borsh(event)`) to the program's event coder.
 */
export function parseEmitCpiEvents<E = unknown>(
  program: {
    programId: PublicKey;
    coder: {
      events: {
        decode(log: string): { name: string; data: unknown } | null;
      };
    };
  },
  tx: VersionedTransactionResponse,
): { name: string; data: E }[] {
  if (!tx.meta?.innerInstructions) return [];

  const accountKeys = tx.transaction.message.getAccountKeys({
    accountKeysFromLookups: tx.meta.loadedAddresses,
  });

  const out: { name: string; data: E }[] = [];

  for (const group of tx.meta.innerInstructions) {
    for (const inner of group.instructions) {
      const ixProgramId = accountKeys.get(inner.programIdIndex);
      // Check that the inner IX whose program is our program (self-cpi)
      if (!ixProgramId || !ixProgramId.equals(program.programId)) continue;

      // Reject inner IXs that are shorter than 16 bytes (event discriminator is at bytes 8..16)
      const raw = utils.bytes.bs58.decode(inner.data);
      if (raw.length < 16) continue;

      // Strip the first 8 bytes (the IX tag) and leave the discriminator an event
      // First 8 bytes = the discriminator that routes the self‑CPI to Anchor's hidden event handler
      const eventBytes = raw.subarray(8);
      // We encode everything to base64 (Anchor event decoder was designed for emit!, which logs program data as base64)
      // Returns {name, data}, or null
      const eventBase64 = utils.bytes.base64.encode(Buffer.from(eventBytes));

      const decoded = program.coder.events.decode(eventBase64);
      if (decoded) out.push({ name: decoded.name, data: decoded.data as E });
    }
  }

  return out;
}

/**
 * Live `emit_cpi!` event listener. WebSocket-subscribes to logs for
 * `program.programId`; for every tx that touches the program, fetches the
 * transaction and pipes any matching inner-instruction events to `callback`.
 *
 * Returns an `onLogs` subscription id. Unsubscribe with
 * `connection.removeOnLogsListener(id)`.
 *
 * Notes:
 * - WS subscription registration is async; if you `send` immediately after
 *   subscribing you can race the activation. Wait a tick before sending or
 *   subscribe at startup.
 * - `getTransaction` may briefly 404 right after the WS push — we retry a
 *   handful of times.
 */
export function addCpiEventListener<E = unknown>(
  program: {
    programId: PublicKey;
    coder: {
      events: {
        decode(log: string): { name: string; data: unknown } | null;
      };
    };
  },
  connection: Connection,
  eventName: string,
  callback: (event: E, slot: number, signature: string) => void,
  commitment: Finality = "confirmed",
): number {
  return connection.onLogs( // connection.onLogs opens a RPC Websocket connection which will push a notification for every tx that touches our program
    program.programId,
    async (logs, ctx) => {
      if (logs.err) return;

      // Fetch the full transaction with retry
      // Websocket push might arrive slightly before the validator has indexed the TX for "getTransaction"
      let tx: VersionedTransactionResponse | null = null;
      for (let attempt = 0; attempt < 5; attempt++) {
        tx = await connection.getTransaction(logs.signature, {
          commitment,
          maxSupportedTransactionVersion: 0,
        });
        if (tx) break;
        // 200ms wait time before retrying
        await new Promise((r) => setTimeout(r, 200));
      }
      if (!tx) return;

      // Parse the emit CPI event
      for (const ev of parseEmitCpiEvents<E>(program, tx)) {
        if (ev.name === eventName) {
          callback(ev.data, ctx.slot, logs.signature);
        }
      }
    },
    commitment,
  );
}

/**
 * True if `err` is a SendTransactionError or AnchorError. Used by tests that
 * only need to assert "this transaction was rejected", regardless of reason.
 */
export function isTxError(err: unknown): boolean {
  if (err == null || typeof err !== "object") return false;
  const name = (err as { name?: string }).name ?? "";
  const message = (err as { message?: string }).message ?? "";
  return (
    name === "SendTransactionError" ||
    name === "AnchorError" ||
    /Transaction|Simulation|custom program error|signature verification|0x/i.test(
      message,
    )
  );
}
