use shm_stream::query::QueryHandler;
use shm_stream::query::server::Server;
use solana_account::ReadableAccount;
use solana_pubkey::Pubkey;
use solana_runtime::{bank::Bank, bank_forks::BankForks};
use std::sync::{Arc, RwLock};
use std::thread;

pub const DEFAULT_ADDR: &str = "/tmp/solana-lookup.sock";

#[allow(dead_code)]
pub struct ServerHandle {
    handle: thread::JoinHandle<()>,
}

pub fn spawn_server(
    bank_provider: BankProvider,
    addr: Option<&str>,
) -> std::io::Result<ServerHandle> {
    let addr = addr.unwrap_or(DEFAULT_ADDR).to_owned();
    let _ = std::fs::remove_file(&addr);
    let server = Server::new(&addr);

    let lookup = Arc::new(AccountLookup { bank_provider });

    let handle = thread::spawn(move || {
        let _ = server.run(lookup);
    });

    Ok(ServerHandle { handle })
}

struct AccountLookup {
    bank_provider: BankProvider,
}

impl QueryHandler for AccountLookup {
    fn handle_batch(&self, keys: &[[u8; 32]], results: &mut Vec<Option<Vec<u8>>>) {
        results.reserve(keys.len());
        let root_bank = self.bank_provider.root_bank();
        for key in keys {
            let account_key = Pubkey::new_from_array(*key);
            match root_bank
                .rc
                .accounts
                .load_with_fixed_root(&root_bank.ancestors, &account_key)
                .map(|(account, _rent)| account)
            {
                Some(account)
                    if account.owner() == &solana_address_lookup_table_interface::program::id() =>
                {
                    let data = account.data().to_vec();
                    results.push(Some(data));
                }
                _ => results.push(None),
            }
        }
    }
}

#[derive(Clone)]
pub struct BankProvider(pub Arc<RwLock<BankForks>>);

impl BankProvider {
    pub fn working_bank(&self) -> Arc<Bank> {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .working_bank()
    }
    pub fn bank(&self, bank_slot: u64) -> Option<Arc<Bank>> {
        self.0
            .read()
            .unwrap_or_else(|e| e.into_inner())
            .get(bank_slot)
    }

    pub fn root_bank(&self) -> Arc<Bank> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).root_bank()
    }
}
