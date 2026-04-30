import { BN } from "@coral-xyz/anchor";
import {
  Keypair,
  SystemProgram,
  Transaction,
  sendAndConfirmTransaction,
} from "@solana/web3.js";
import {
  TOKEN_2022_PROGRAM_ID,
  createBurnCheckedInstruction,
} from "@solana/spl-token";
import { expect } from "chai";

import {
  DECIMALS,
  TestContext,
  addCpiEventListener,
  createAta,
  createToken2022Mint,
  deriveAuthorityPda,
  ensureFunded,
  initializeProgram,
  isTxError,
  parseEmitCpiEvents,
  setup,
  toBaseUnits,
  tokenAccountAmount,
} from "./helpers";

describe("wallet-pattern (TS port of Rust integration tests)", () => {
  let ctx: TestContext;

  before(async () => {
    ctx = await setup();
  });

  /* ************************************************************************* */
  /* initialize
  /* ************************************************************************* */

  describe("\nInitialize", () => {
    it("Initializes the authority account", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();

      const pdaFromHelper = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );
      const pdaFromTest = deriveAuthorityPda(mint.publicKey);

      console.log("    Mint            :", mint.publicKey.toBase58());
      console.log("    PDA (helper)    :", pdaFromHelper.toBase58());
      console.log("    PDA (re-derived):", pdaFromTest.toBase58());
      expect(pdaFromHelper.toBase58()).to.equal(pdaFromTest.toBase58());

      const account = await ctx.program.account.authority.fetch(pdaFromHelper);
      console.log("    Stored authority:", account.authority.toBase58());
      console.log("    Expected        :", authority.publicKey.toBase58());
      expect(account.authority.toBase58()).to.equal(authority.publicKey.toBase58());
    });

    it("Fails when the admin signer is not the hardcoded admin", async () => {
      const mint = Keypair.generate();
      const wrongAdmin = Keypair.generate();
      await ensureFunded(ctx.connection, wrongAdmin.publicKey, 10_000_000_000);

      const authorityPda = deriveAuthorityPda(mint.publicKey);

      // The wrong admin funds + creates the mint locally so the failure can
      // only come from the on-chain `address = AHYic5...` constraint on the
      // `admin` account, not from a missing mint.
      await createToken2022Mint(ctx.connection, wrongAdmin, mint, authorityPda);

      // Build the ix via Anchor for ergonomics, but send it through a
      // hand-built tx so the provider wallet does NOT silently sign and so
      // Anchor's account resolution can't substitute the `admin` account
      // with the provider's (correct) admin.
      const ix = await ctx.program.methods
        .initialize()
        .accountsPartial({
          admin: wrongAdmin.publicKey,
          authority: wrongAdmin.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          systemProgram: SystemProgram.programId,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .instruction();

      console.log("    Wrong admin     :", wrongAdmin.publicKey.toBase58());
      let threw = false;
      let errMsg = "";
      try {
        const tx = new Transaction().add(ix);
        await sendAndConfirmTransaction(ctx.connection, tx, [wrongAdmin], {
          commitment: "confirmed",
        });
      } catch (err) {
        threw = true;
        errMsg = (err as Error).message ?? String(err);
        console.log("    Rejected (good) :", errMsg.split("\n")[0]);
        expect(isTxError(err)).to.equal(true);
      }
      console.log("    Threw           :", threw);
      expect(threw, "Initialize should fail with wrong admin address").to.equal(
        true,
      );
    });

    it("Fails on a duplicate initialize for the same mint", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      console.log("    PDA             :", authorityPda.toBase58());
      let threw = false;
      let errMsg = "";
      try {
        await ctx.program.methods
          .initialize()
          .accountsPartial({
            admin: ctx.admin.publicKey,
            authority: authority.publicKey,
            authorityAccount: authorityPda,
            mint: mint.publicKey,
            systemProgram: SystemProgram.programId,
            tokenProgram: TOKEN_2022_PROGRAM_ID,
          })
          .signers([ctx.admin])
          .rpc({ commitment: "confirmed" });
      } catch (err) {
        threw = true;
        errMsg = (err as Error).message ?? String(err);
        console.log("    Rejected (good) :", errMsg.split("\n")[0]);
        expect(isTxError(err)).to.equal(true);
      }
      console.log("    Threw           :", threw);
      expect(
        threw,
        "Double initialization should fail (PDA already exists)",
      ).to.equal(true);
    });
  });

  /* ************************************************************************* */
  /* mint_token
  /* ************************************************************************* */

  describe("\nMint_token", () => {
    it("Mints tokens when called by the stored authority", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      const amount = new BN(1_000_000);
      console.log("    Minting amount  :", amount.toString());
      await ctx.program.methods
        .mintToken(amount)
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });

      const balance = await tokenAccountAmount(ctx.connection, tokenAccount);
      console.log("    Balance after   :", balance.toString());
      expect(balance.toString()).to.equal(amount.toString());
    });

    it("Fails when signed by a non-stored authority", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      const wrongAuthority = Keypair.generate();
      await ensureFunded(
        ctx.connection,
        wrongAuthority.publicKey,
        1_000_000_000,
      );

      // Build the ix via Anchor but send it through a hand-built tx with
      // only `wrongAuthority` as fee payer + signer, so the provider wallet
      // does not auto-sign and Anchor's resolver does not substitute the
      // `authority` field with the provider's pubkey.
      const ix = await ctx.program.methods
        .mintToken(new BN(1_000_000))
        .accountsPartial({
          authority: wrongAuthority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .instruction();

      console.log("    Stored authority:", authority.publicKey.toBase58());
      console.log("    Wrong authority :", wrongAuthority.publicKey.toBase58());
      let threw = false;
      let errMsg = "";
      try {
        const tx = new Transaction().add(ix);
        await sendAndConfirmTransaction(ctx.connection, tx, [wrongAuthority], {
          commitment: "confirmed",
        });
      } catch (err) {
        threw = true;
        errMsg = (err as Error).message ?? String(err);
        console.log("    Rejected (good) :", errMsg.split("\n")[0]);
        expect(isTxError(err)).to.equal(true);
      }
      console.log("    Threw           :", threw);
      expect(threw, "Minting with wrong authority should fail").to.equal(true);
    });

    it("Succeeds with amount = 0", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      console.log("    Minting amount  : 0");
      await ctx.program.methods
        .mintToken(new BN(0))
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });

      const balance = await tokenAccountAmount(ctx.connection, tokenAccount);
      console.log("    Balance after   :", balance.toString());
      expect(balance.toString()).to.equal("0");
    });

    it("Post-hoc decodes a MintTokenEvent from the confirmed transaction", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      type MintTokenEvent = {
        mint: { toBase58(): string };
        amount: BN;
        authority: { toBase58(): string };
      };

      const amount = new BN(2_500_000);
      const sig = await ctx.program.methods
        .mintToken(amount)
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });
      console.log("    Sig             :", sig);

      // `emit_cpi!` doesn't write `Program data:` log lines, so
      // `program.addEventListener` won't fire. The event payload travels
      // as the data of the program's self-CPI inner instruction; we read
      // it from the confirmed tx and decode via `program.coder.events`.
      const tx = await ctx.connection.getTransaction(sig, {
        commitment: "confirmed",
        maxSupportedTransactionVersion: 0,
      });
      console.log("    Tx fetched      :", tx !== null);
      expect(tx, "Tx should be retrievable").to.not.equal(null);

      const events = parseEmitCpiEvents<MintTokenEvent>(ctx.program, tx!);
      const mintEvents = events.filter((e) => e.name === "mintTokenEvent");
      console.log("    Events decoded  :", events.map((e) => e.name));
      console.log("    MintTokenEvents :", mintEvents.length);
      expect(mintEvents.length, "Exactly one mintTokenEvent").to.equal(1);

      const ev = mintEvents[0].data;
      console.log("    Event.mint      :", ev.mint.toBase58());
      console.log("    Event.amount    :", ev.amount.toString());
      console.log("    Event.authority :", ev.authority.toBase58());
      expect(ev.mint.toBase58()).to.equal(mint.publicKey.toBase58());
      expect(ev.amount.toString()).to.equal(amount.toString());
      expect(ev.authority.toBase58()).to.equal(authority.publicKey.toBase58());
    });

    it("A live CPI event listener picks up MintTokenEvent over WebSocket", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      type MintTokenEvent = {
        mint: { toBase58(): string };
        amount: BN;
        authority: { toBase58(): string };
      };

      // Subscribe BEFORE sending so we don't miss the WS notification.
      let listenerId: number | undefined;
      const eventPromise = new Promise<{
        event: MintTokenEvent;
        slot: number;
        signature: string;
      }>((resolve, reject) => {
        const timeout = setTimeout(
          () => reject(new Error("MintTokenEvent not received within 15s")),
          15_000,
        );
        listenerId = addCpiEventListener<MintTokenEvent>(
          ctx.program,
          ctx.connection,
          "mintTokenEvent",
          (event, slot, signature) => {
            console.log("    [listener] fired (slot", slot + ")");
            clearTimeout(timeout);
            resolve({ event, slot, signature });
          },
        );
      });
      console.log("    Listener id     :", listenerId);

      // WS subscription registration is async; give the validator a moment to
      // register us before the tx confirms, otherwise we can race past the push.
      await new Promise((r) => setTimeout(r, 500));

      const amount = new BN(7_500_000);
      const sig = await ctx.program.methods
        .mintToken(amount)
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });
      console.log("    Sent sig        :", sig);

      // Wait for the event to be received
      try {
        const received = await eventPromise;
        console.log("    Received sig    :", received.signature);
        console.log("    Event.mint      :", received.event.mint.toBase58());
        console.log("    Event.amount    :", received.event.amount.toString());
        console.log("    Event.authority :", received.event.authority.toBase58());
        expect(received.signature).to.equal(sig);
        expect(received.event.mint.toBase58()).to.equal(
          mint.publicKey.toBase58(),
        );
        expect(received.event.amount.toString()).to.equal(amount.toString());
        expect(received.event.authority.toBase58()).to.equal(
          authority.publicKey.toBase58(),
        );
      } finally {
        if (listenerId !== undefined) {
          await ctx.connection.removeOnLogsListener(listenerId);
          console.log("    Listener removed");
        }
      }
    });
  });

  /* ************************************************************************* */
  /* burn_token
  /* ************************************************************************* */

  describe("\nBurn_token", () => {
    it("Mints 10 tokens then burns 5, leaving 5", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      const mintAmount = toBaseUnits(10);
      console.log("    Minting amount  :", mintAmount.toString());
      await ctx.program.methods
        .mintToken(mintAmount)
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });

      const balanceAfterMint = await tokenAccountAmount(
        ctx.connection,
        tokenAccount,
      );
      console.log("    Balance + mint  :", balanceAfterMint.toString());
      expect(balanceAfterMint.toString()).to.equal(mintAmount.toString());

      const burnAmount = toBaseUnits(5);
      console.log("    Burning amount  :", burnAmount.toString());
      await ctx.program.methods
        .burnToken(burnAmount)
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });

      const balanceAfterBurn = await tokenAccountAmount(
        ctx.connection,
        tokenAccount,
      );
      const expected = mintAmount.sub(burnAmount);
      console.log("    Balance + burn  :", balanceAfterBurn.toString());
      console.log("    Expected        :", expected.toString());
      expect(balanceAfterBurn.toString()).to.equal(expected.toString());
    });

    it("Rejects a direct burn_checked from a non-delegate signer (permanent delegate enforced)", async () => {
      const mint = Keypair.generate();
      const authority = Keypair.generate();
      await ensureFunded(ctx.connection, authority.publicKey, 1_000_000_000);

      const authorityPda = await initializeProgram(
        ctx,
        mint,
        authority.publicKey,
      );

      const tokenAccount = await createAta(
        ctx.connection,
        ctx.admin,
        ctx.admin.publicKey,
        mint.publicKey,
      );

      const mintAmount = toBaseUnits(10);
      console.log("    Minting amount  :", mintAmount.toString());
      await ctx.program.methods
        .mintToken(mintAmount)
        .accountsPartial({
          authority: authority.publicKey,
          authorityAccount: authorityPda,
          mint: mint.publicKey,
          tokenAccount,
          tokenProgram: TOKEN_2022_PROGRAM_ID,
        })
        .signers([authority])
        .rpc({ commitment: "confirmed" });

      const balanceAfterMint = (
        await tokenAccountAmount(ctx.connection, tokenAccount)
      ).toString();
      console.log("    Balance + mint  :", balanceAfterMint);
      expect(balanceAfterMint).to.equal(mintAmount.toString());

      const intruder = Keypair.generate();
      await ensureFunded(ctx.connection, intruder.publicKey, 1_000_000_000);
      console.log("    Intruder        :", intruder.publicKey.toBase58());

      const burnAmount = toBaseUnits(5);
      console.log("    Intruder burn   :", burnAmount.toString());
      const badBurnIx = createBurnCheckedInstruction(
        tokenAccount,
        mint.publicKey,
        intruder.publicKey,
        BigInt(burnAmount.toString()),
        DECIMALS,
        [],
        TOKEN_2022_PROGRAM_ID,
      );

      let threw = false;
      let errMsg = "";
      try {
        const tx = new Transaction().add(badBurnIx);
        await sendAndConfirmTransaction(ctx.connection, tx, [intruder], {
          commitment: "confirmed",
        });
      } catch (err) {
        threw = true;
        errMsg = (err as Error).message ?? String(err);
        console.log("    Rejected (good) :", errMsg.split("\n")[0]);
        expect(isTxError(err)).to.equal(true);
      }
      console.log("    Threw           :", threw);
      expect(
        threw,
        "Burning without going through the permanent delegate should fail",
      ).to.equal(true);

      const balanceFinal = (
        await tokenAccountAmount(ctx.connection, tokenAccount)
      ).toString();
      console.log("    Balance final   :", balanceFinal);
      console.log("    Expected        :", mintAmount.toString());
      expect(balanceFinal).to.equal(
        mintAmount.toString(),
        "Balance must remain unchanged after a rejected burn",
      );
    });
  });
});
