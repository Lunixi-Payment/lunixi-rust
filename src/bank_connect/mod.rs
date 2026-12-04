//! Bank accounts (`/api/v1/bank-connect`): connected accounts, balances,
//! transactions, POS accounts, outgoing transfers, saved recipients and
//! currency exchange.
//!
//! * [`BankConnect`] (`client.bank_connect()`) — banks, connections,
//!   accounts, balances, transactions and `request_sync`.
//! * [`BankConnectPosAccounts`] (`bank_connect().pos_accounts()`) — the
//!   bank's merchant (POS) records, checked against [`BANK_POS_FILTERS`].
//! * [`BankConnectTransfers`] (`bank_connect().transfers()`),
//!   [`BankConnectTransferRecipients`]
//!   (`bank_connect().transfer_recipients()`) and [`BankConnectFx`]
//!   (`bank_connect().fx()`) — checked against [`BANK_TRANSFER_ROUTES`].
//! * [`BankAccountTransactionReceived`], [`BankTransferWebhookData`],
//!   [`BankPosDayClosed`], [`BankConnectionProviderChanged`] — verified
//!   webhook data.

mod client;
mod values;
mod webhook;

pub use client::{
    BankConnect, BankConnectFx, BankConnectPosAccounts, BankConnectTransferRecipients,
    BankConnectTransfers,
};
pub use values::*;
pub use webhook::{
    BankAccountTransactionReceived, BankConnectionAccountLink, BankConnectionProviderChanged,
    BankPosDayClosed, BankTransferWebhookData,
};
