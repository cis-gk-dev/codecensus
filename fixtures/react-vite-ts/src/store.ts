import { configureStore, createSlice } from '@reduxjs/toolkit';

const slice = createSlice({
  name: 'orders',
  initialState: [] as any[],
  reducers: {
    added(state, action: { payload: any }) {
      state.push(action.payload);
    },
  },
});

export const store = configureStore({ reducer: slice.reducer });
export const { added } = slice.actions;
export type Row = { id: number; meta: any };
