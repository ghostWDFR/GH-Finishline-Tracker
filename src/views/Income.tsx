import { Wallet } from "lucide-react";
import { api } from "../lib/api";
import { Ledger, type LedgerKind } from "../components/Ledger";

const INCOME: LedgerKind = {
  kind: "income",
  dateKey: "received",
  partyKey: "payer",
  summary: api.incomeSummary,
  icon: (size) => <Wallet size={size} />,
  color: "var(--ok)",
  palette: ["var(--ok)", "var(--accent)", "var(--p3)", "var(--violet)", "var(--orange)", "var(--muted)"],
  categories: ["Salary", "Freelance", "Sales", "Royalties", "Refund", "Gift", "Other"],
  text: {
    title: "Income",
    subtitle: "Salary and other money you received. Each entry is a Markdown file in Income/.",
    add: "Add income",
    emptyTitle: "No income recorded",
    emptyBody: "Record each payment you receive — salary, client invoices, sales — with its amount and date.",
    panel: "Received",
    monthsWith: "with income",
    total: "Received in this period",
    nothing: "Nothing was received in this period.",
    undated: "Open the entry and set the day it was received.",
    what: "What it was",
    whatExample: "Salary",
    party: "Paid by",
    partyExample: "Company or client",
    day: "Received on",
    categoryExample: "Salary, Freelance…",
    project: "Earned by project",
    saved: "Income entry saved",
    deleted: "Income entry deleted — moved to Archive/Deleted",
    amountExample: "1500",
  },
};

export function Income() {
  return <Ledger of={INCOME} />;
}
