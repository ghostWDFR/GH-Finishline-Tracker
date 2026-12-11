import { Receipt } from "lucide-react";
import { api } from "../lib/api";
import { Ledger, type LedgerKind } from "../components/Ledger";
import { lazy, tr } from "../lib/i18n";

const EXPENSES: LedgerKind = {
  kind: "expense",
  dateKey: "paid",
  partyKey: "payee",
  summary: api.expenseSummary,
  icon: (size) => <Receipt size={size} />,
  color: "var(--orange)",
  palette: ["var(--orange)", "var(--p1)", "var(--violet)", "var(--p3)", "var(--accent)", "var(--muted)"],
  categories: () => [tr("Hardware"), tr("Software"), tr("Services"), tr("Contractors"), tr("Marketing"), tr("Fees"), tr("Taxes"), tr("Travel"), tr("Other")],
  amountExample: "250",
  monthWith: "month with expenses",
  text: lazy({
    title: "Expenses",
    subtitle: "One-off purchases and bills. Each entry is a Markdown file in Expenses/. Payments that repeat belong in Subscriptions.",
    add: "Add expense",
    emptyTitle: "No expenses recorded",
    emptyBody: "Record each one-off payment — hardware, a contractor's invoice, a store fee — with its amount and date.",
    panel: "Spent",
    total: "Spent in this period",
    nothing: "Nothing was spent in this period.",
    undated: "Open the entry and set the day it was paid.",
    what: "What it was",
    whatExample: "Graphics tablet",
    party: "Paid to",
    partyExample: "Shop or contractor",
    day: "Paid on",
    categoryExample: "Hardware, Services…",
    project: "Spent on project",
    saved: "Expense entry saved",
    deleted: "Expense entry deleted — moved to Archive/Deleted",
  }),
};

export function Expenses() {
  return <Ledger of={EXPENSES} />;
}
