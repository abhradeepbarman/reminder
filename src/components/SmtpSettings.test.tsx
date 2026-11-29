import { screen, waitFor, within } from "@testing-library/react";
import { describe, expect, it } from "vitest";
import { renderApp } from "../test/renderApp";

const saved = {
  host: "smtp.gmail.com",
  port: 587,
  security: "starttls" as const,
  username: "me@gmail.com",
  fromAddress: "me@gmail.com",
  fromName: "Reminder",
  recipient: "me@gmail.com",
  enabled: true,
  hasPassword: true,
  updatedAt: 0,
};

async function openSettings(setup?: Parameters<typeof renderApp>[0]) {
  const ctx = await renderApp(setup);
  await ctx.user.click(screen.getByRole("button", { name: "Email settings" }));
  const dialog = await screen.findByRole("dialog", { name: "Email notifications" });
  return { ...ctx, dialog };
}

const field = (dialog: HTMLElement, label: RegExp) => within(dialog).getByLabelText(label) as HTMLInputElement;

describe("SmtpSettings", () => {
  it("fills provider presets and adjusts port with security", async () => {
    const { user, dialog } = await openSettings();
    await user.click(within(dialog).getByRole("button", { name: "Yahoo" }));
    expect(field(dialog, /SMTP host/).value).toBe("smtp.mail.yahoo.com");
    expect(field(dialog, /Port/).value).toBe("465");
    expect((within(dialog).getByLabelText("Security") as HTMLSelectElement).value).toBe("tls");

    await user.selectOptions(within(dialog).getByLabelText("Security"), "starttls");
    expect(field(dialog, /Port/).value).toBe("587");
    await user.click(within(dialog).getByRole("button", { name: "Gmail" }));
    expect(within(dialog).getByText(/App Password/)).toBeInTheDocument();
  });

  it("saves a new configuration with the password", async () => {
    const { backend, user, dialog } = await openSettings();
    await user.click(within(dialog).getByRole("button", { name: "Gmail" }));
    await user.type(field(dialog, /Username/), "me@gmail.com");
    await user.type(field(dialog, /Password/), "app-pass");
    await user.type(field(dialog, /From address/), "me@gmail.com");
    await user.type(field(dialog, /Send reminders to/), "me@gmail.com");
    await user.click(within(dialog).getByRole("button", { name: "Save" }));

    expect(backend.callsTo("smtp_save")).toEqual([
      {
        input: {
          host: "smtp.gmail.com",
          port: 587,
          security: "starttls",
          username: "me@gmail.com",
          fromAddress: "me@gmail.com",
          fromName: "Reminder",
          recipient: "me@gmail.com",
          enabled: true,
          password: "app-pass",
        },
      },
    ]);
    expect(await screen.findByText("Email settings saved")).toBeInTheDocument();
    await waitFor(() => expect(screen.queryByText(/Email reminders are off/)).toBeNull());
  });

  it("loads saved settings and keeps the stored password when left blank", async () => {
    const { backend, user, dialog } = await openSettings((b) => (b.smtp = saved));
    await waitFor(() => expect(field(dialog, /SMTP host/).value).toBe("smtp.gmail.com"));
    expect(within(dialog).getByText("(stored)")).toBeInTheDocument();
    expect(field(dialog, /Password/).placeholder).toBe("Leave blank to keep current");

    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    const [{ input }] = backend.callsTo("smtp_save") as { input: Record<string, unknown> }[];
    expect(input.password).toBeUndefined();
    expect("hasPassword" in input || "updatedAt" in input).toBe(false);
  });

  it("sends a test email with the current, unsaved values", async () => {
    const { backend, user, dialog } = await openSettings((b) => (b.smtp = saved));
    await waitFor(() => expect(field(dialog, /SMTP host/).value).toBe("smtp.gmail.com"));
    await user.clear(field(dialog, /Send reminders to/));
    await user.type(field(dialog, /Send reminders to/), "other@example.com");
    await user.click(within(dialog).getByRole("button", { name: "Send test email" }));
    expect(backend.callsTo("smtp_test")[0]).toMatchObject({ input: { recipient: "other@example.com" } });
    expect(await screen.findByText("Test email sent to other@example.com")).toBeInTheDocument();
    expect(backend.callsTo("smtp_save")).toHaveLength(0);
  });

  it("shows SMTP errors inline", async () => {
    const { backend, user, dialog } = await openSettings((b) => (b.smtp = saved));
    await waitFor(() => expect(field(dialog, /SMTP host/).value).toBe("smtp.gmail.com"));
    backend.failNext.set("smtp_test", "email error: 535 Username and Password not accepted");
    await user.click(within(dialog).getByRole("button", { name: "Send test email" }));
    expect(await within(dialog).findByText(/535 Username and Password not accepted/)).toBeInTheDocument();
  });

  it("can disable email and shows the banner again", async () => {
    const { user, dialog } = await openSettings((b) => (b.smtp = saved));
    await waitFor(() => expect(field(dialog, /SMTP host/).value).toBe("smtp.gmail.com"));
    await user.click(within(dialog).getByLabelText("Send reminder emails"));
    await user.click(within(dialog).getByRole("button", { name: "Save" }));
    expect(await screen.findByText(/Email reminders are off/)).toBeInTheDocument();
  });

  it("removes settings after confirmation", async () => {
    const { backend, user, dialog } = await openSettings((b) => (b.smtp = saved));
    await user.click(await within(dialog).findByRole("button", { name: "Remove" }));
    await user.click(within(screen.getByRole("dialog", { name: "Remove email settings" })).getByRole("button", { name: "Remove" }));
    expect(backend.callsTo("smtp_delete")).toHaveLength(1);
    expect(await screen.findByText(/Email reminders are off/)).toBeInTheDocument();
  });
});
