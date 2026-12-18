import axios from 'axios';

export async function loadLedger(id: string): Promise<unknown> {
  const xhr = new XMLHttpRequest();
  xhr.open('GET', `https://ledger-internal.corp.example/ledger/${id}`);
  return axios.get<unknown>(`/api/ledger/${id}`);
}
