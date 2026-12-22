# Accounts and invitations

[All flows](README.md) · [Next · Classroom](classroom.md)

## 02 · Sending a teacher invitation

In User accounts, the administrator selects Teacher and enters a name and email. The backend saves the account before asking Resend to deliver the invitation.

```mermaid
flowchart TD
    A["Admin creates a teacher"] --> B{"Email enabled?"}
    B -->|No| C["Admin supplies the initial password"]
    C --> D["Teacher signs in directly"]
    B -->|Yes| E["Save pending teacher and a hashed link token"]
    E --> F["Ask Resend to send the email"]
    F --> G{"Email received?"}
    G -->|Yes| H["Teacher opens the latest link"]
    G -->|No| I["Check address, spam and delivery status"]
    I --> J["Admin uses Resend link on the existing account"]
    J -->|Replace token| F
```

**Check** Staging delivery from noreply@mail.ourenglishdesk.fyi to a second mailbox is confirmed. A failed send leaves the account in the directory. Correct the address if needed and resend from that account.

**Configuration** All three backend email settings must be present to enable invitations. Leaving all three empty enables manual passwords. Partial configuration stops startup. The API field `invitation_sent` records provider acceptance. Public registration creates students only.

[Email settings](../../README.md#teacher-invitation-emails) · [Account creation](../../backend/src/accounts.rs) · [Resend and setup](../../backend/src/invitations.rs)

## 03 · Using a password setup link

Only active teachers awaiting their first password can use this flow. The teacher opens the latest invitation and chooses a password. Existing users sign in normally.

```mermaid
flowchart TD
    A["Teacher opens the email link"] --> B["Enter and confirm a new password"]
    B --> C{"Passwords match?"}
    C -->|No| B
    C -->|Yes| D{"Link still valid?"}
    D -->|Yes| E["Save the password and consume the link"]
    E --> F["Teacher signs in with the invited email"]
    D -->|No| G["Reject setup and check the account"]
    G --> H{"Active and pending?"}
    H -->|Yes| I["Admin resends a fresh link"]
    H -->|No| J["Sign in if set up or contact the admin"]
```

**Check** Links expire after 24 hours. A superseded link can still display the form. On staging, submission failed after resend, the new link worked once and neither link could change the saved password.

**Retry** Editing a pending account also invalidates the earlier link. Use the latest invitation to restart. Once the password is set, the administrator cannot resend an invitation. The setup page removes the token from the address bar. Keep the original email private.

[Staging test](../../README.md#verify-delivery-on-staging) · [Results](../../deploy/render.md#teacher-invitation-email) · [Password form](../../frontend/src/password_setup.rs) · [Token checks](../../backend/src/invitations.rs)
