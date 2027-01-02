# Invites and password links

Jan 1, 2027 · Jonas

An admin makes a link that lets one person sign up, or lets a user choose a new password, and passes it on however they like. Nothing is emailed: that would need a mail server set up, and copying a link covers both. Status: built (`crates/core/src/invites.rs`, `crates/server/src/api/invites.rs`, migrations 0058 and 0059).

## Invites

Manage → Users → **Invite** asks for a name and, if you like, a message, and shows a link, `/invite#{token}`, once. It works for 7 days. Invites nobody has used are listed above the users, where they can be revoked; expired ones stay until removed, so it's clear why a link stopped working.

The message is plain text, up to 1000 characters. It's shown at the top of the page the link opens, to anyone who has the link, and is removed with the invite.

Whoever opens the link can change the name, then chooses a password or continues with a sign-in provider. They're signed in right away, as a viewer. TVs and apps then pair as usual (`/pair`).

- **The invite is the approval**, also with a provider whose new people wait. Someone already waiting is let in by using one.
- **Allowed groups still apply.** An invite doesn't get around a provider's groups, and its admin group still makes admins.
- **People who already have an account** with the provider are signed in, and the invite isn't used up. A matching email still asks "Is this you?"; "No" makes the new account with the invite.
- **No admin invites.** Make someone an admin afterwards, so a link that goes astray can't give away the server.
- **Everyone sees every library** until there's library access per user.

## Password links

⋯ → **Password link…** on a user makes `/reset-password#{token}`, which works for a day. The current password works until the link is used; then the user is signed out in other browsers, and on TVs and apps unless they untick that. A user has one at a time, and it ends when their password changes some other way or they're turned off.

## How they work

- **Used up by what they're for, not by being opened.** Chat apps open links to preview them. The link is removed in the same transaction that makes the account or sets the password, so a taken name or short password doesn't cost it, and two people can't both use it.
- **The token is 24 random bytes**, and only its SHA-256 is stored. It comes after `#`, which browsers don't send, and goes to the server in request bodies, so it stays out of access logs.
- **No slow hashing without a good link**, since anyone can call the endpoints.
- Links start with the server's public address, or the address the admin is using if none is set; the panel says so.

## Decided against

- **Accounts saved only in the browser.** Clearing cookies or changing phones would lose the account and its history.
- **Passkeys**, for now: they need HTTPS and a domain, which many home servers don't have.
