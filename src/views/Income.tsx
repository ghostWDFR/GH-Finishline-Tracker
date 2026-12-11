import { Wallet } from "lucide-react";
import { api } from "../lib/api";
import { Ledger, type LedgerKind } from "../components/Ledger";
import { lazy, tr } from "../lib/i18n";

const INCOME: LedgerKind = {
  kind: "income",
  dateKey: "received",
  partyKey: "payer",
  summary: api.incomeSummary,
  icon: (size) => <Wallet size={size} />,
  color: "var(--ok)",
  palette: ["var(--ok)", "var(--accent)", "var(--p3)", "var(--violet)", "var(--orange)", "var(--muted)"],
  categories: () => [tr("Salary"), tr("Freelance"), tr("Sales"), tr("Royalties"), tr("Refund"), tr("Gift"), tr("Other")],
  amountExample: "1500",
  monthWith: "month with income",
  text: lazy({
    title: "Income",
    subtitle: "Salary and other money you received. Each entry is a Markdown file in Income/.",
    add: "Add income",
    emptyTitle: "No income recorded",
    emptyBody: "Record each payment you receive — salary, client invoices, sales — with its amount and date.",
    panel: "Received",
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
  }),
};

export function Income() {
  return <Ledger of={INCOME} />;
}
