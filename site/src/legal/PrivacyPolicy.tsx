import { Ext, HOME, LegalPage, type LegalSection } from "./LegalPage";
import { REPO_URL } from "../config";

export const PRIVACY_UPDATED = "2026-12-21";

const ISSUES = `${REPO_URL}/issues`;
const ADVISORY = `${REPO_URL}/security/advisories/new`;

const sections: LegalSection[] = [
  {
    id: "summary",
    title: "Summary",
    body: (
      <>
        <ul>
          <li>Freyr runs on your computer and talks directly to your mail provider. <strong>There is no Freyr server</strong>, so your mail, contacts and credentials never pass through the project.</li>
          <li>We do not collect, store, sell, rent or share your personal data or the contents of your mailbox. We show no ads and do not use your data to train AI models.</li>
          <li>Sign-in tokens and app passwords are kept in your operating system's keychain on your own device.</li>
          <li>The only telemetry is an anonymous hourly ping that carries no identifiers. You can turn it off.</li>
        </ul>
      </>
    ),
  },
  {
    id: "who",
    title: "Who we are and what this covers",
    body: (
      <>
        <p>
          Freyr is an independent, open-source desktop mail client, maintained on <Ext href={REPO_URL}>GitHub</Ext> and released under the
          Apache License 2.0. In this policy, "Freyr", "we" and "us" mean the project and its maintainers. "You" means anyone who uses the
          app or visits this website.
        </p>
        <p>This policy covers:</p>
        <ul>
          <li>the Freyr desktop app for Windows, macOS and Linux, including official release builds, which come with Freyr's own Google and Microsoft sign-in clients built in;</li>
          <li>this website.</li>
        </ul>
        <p>
          If you build Freyr from source with your own OAuth client, the app behaves the same way, but your client is governed by your own
          Google Cloud or Microsoft Entra settings.
        </p>
      </>
    ),
  },
  {
    id: "data-accessed",
    title: "Information the app accesses",
    body: (
      <>
        <p>To work as a mail client, Freyr needs access to some of your data. It accesses only what you connect, and only on your device:</p>
        <ul>
          <li><strong>Account details:</strong> the email address and display name of each account you add, and your provider type.</li>
          <li><strong>Mail data:</strong> messages, headers (sender, recipients, subject, date), bodies, attachments, labels or folders, and read, starred and archived state.</li>
          <li><strong>Credentials:</strong> OAuth refresh and access tokens (Google, Microsoft), or the app password you enter for IMAP/SMTP accounts.</li>
          <li><strong>Settings:</strong> your preferences, such as theme, notification options, installed extensions and whether the usage ping is on.</li>
        </ul>
        <p>Freyr does not access your contacts, calendar, files in cloud storage or any other data in your account.</p>
      </>
    ),
  },
  {
    id: "use",
    title: "How the app uses that information",
    body: (
      <>
        <p>Freyr uses your data only to provide the features you use, on your device:</p>
        <ul>
          <li>showing your mailboxes and messages, and searching them;</li>
          <li>composing, replying to, forwarding and sending mail on your behalf when you choose to send;</li>
          <li>organizing mail when you ask it to: marking as read or unread, starring, archiving, labeling, moving and moving to the trash;</li>
          <li>keeping your mailbox in sync and showing desktop notifications for new mail;</li>
          <li>staying signed in without asking for your password each time.</li>
        </ul>
        <p>
          We never receive your data, so nobody on the project can read your mail. Freyr does not use mail data for advertising, profiling,
          credit decisions or training machine-learning models, and does not transfer it to anyone else.
        </p>
      </>
    ),
  },
  {
    id: "storage",
    title: "Where your data is stored",
    body: (
      <>
        <ul>
          <li>
            <strong>Tokens and passwords</strong> go only to your operating system's credential store: Windows Credential Manager, macOS Keychain or
            the Secret Service on Linux. The app never writes them to a file.
          </li>
          <li>
            <strong>Messages</strong> are fetched from your provider and held in memory while the app runs. Freyr does not keep its own copy of your
            mailbox on disk; your provider remains the source of truth.
          </li>
          <li>
            <strong>Account list and settings</strong> are saved as <code>accounts.json</code> and <code>settings.json</code> in a <code>Freyr</code> folder
            in your user configuration directory. These files contain no passwords or tokens and, on Linux and macOS, only your user can read them.
          </li>
          <li><strong>Downloaded updates</strong> are staged in an <code>updates</code> folder in the same place until they are installed.</li>
        </ul>
        <p>Nothing on this list leaves your computer except your mail actions, which go to your own provider.</p>
      </>
    ),
  },
  {
    id: "google",
    title: "Google user data",
    body: (
      <>
        <p>
          When you sign in with Google, Freyr asks for one permission: <code>https://www.googleapis.com/auth/gmail.modify</code>. It lets the app read,
          compose, send and organize your Gmail (for example, mark as read, label, archive and move to the trash). It does <strong>not</strong> allow
          deleting mail permanently. Freyr needs this scope because reading, sending and organizing your mail is what a mail client does.
        </p>
        <p>The data obtained through this scope is used only as described in the sections above: it is processed on your device to provide
          Freyr's user-facing mail features and is never sent to a server run by the project.</p>
        <blockquote>
          Freyr's use and transfer to any other app of information received from Google APIs will adhere to the{" "}
          <Ext href="https://developers.google.com/terms/api-services-user-data-policy">Google API Services User Data Policy</Ext>, including the
          Limited Use requirements.
        </blockquote>
        <p>In particular, Freyr:</p>
        <ul>
          <li>uses Google user data only to provide or improve the mail features you can see in the app;</li>
          <li>does not transfer Google user data to others, except as needed to provide those features, to comply with law, or as part of a merger or acquisition with your consent;</li>
          <li>does not use or transfer Google user data for serving ads, including retargeting, personalized or interest-based advertising;</li>
          <li>does not allow humans to read your data, unless you give explicit consent for specific messages (for example, by pasting them into a bug report yourself), it is necessary for security purposes such as investigating abuse, or it is required by law;</li>
          <li>does not use Google user data to develop, improve or train generalized or non-personalized AI or machine-learning models.</li>
        </ul>
        <p>
          You can revoke Freyr's access at any time from your{" "}
          <Ext href="https://myaccount.google.com/connections">Google Account's third-party connections page</Ext>. Removing a Google account inside
          Freyr also revokes the grant at Google.
        </p>
      </>
    ),
  },
  {
    id: "microsoft",
    title: "Microsoft and other providers",
    body: (
      <>
        <p>
          When you sign in with Microsoft (Outlook.com, Hotmail, Live, Microsoft 365), Freyr requests <code>Mail.ReadWrite</code>, <code>Mail.Send</code>,{" "}
          <code>User.Read</code>, <code>offline_access</code> and the standard <code>openid</code>, <code>profile</code> and <code>email</code> permissions.
          They are used in the same way as the Google permission: to read, send and organize your mail and to stay signed in. You can revoke access at{" "}
          <Ext href="https://account.live.com/consent/Manage">Microsoft's app permissions page</Ext> or, for work accounts, through your organization.
        </p>
        <p>
          For iCloud, Yahoo, Fastmail, Proton Bridge and other IMAP/SMTP servers, Freyr signs in with the app password you enter and connects only to
          that provider's servers over encrypted connections.
        </p>
      </>
    ),
  },
  {
    id: "connections",
    title: "Network connections the app makes",
    body: (
      <>
        <p>Freyr connects only to the following places:</p>
        <ul>
          <li><strong>Your mail provider</strong>, to sign in, sync, send and search your own mail.</li>
          <li>
            <strong>GitHub</strong>, to check for updates and download them, show release notes, read the extension catalog and send the optional
            usage ping (see below). GitHub sees your IP address as part of these requests, as any web server would.
          </li>
          <li>
            <strong>Server lookup</strong>, only when you add an account by email address and password: Freyr looks up the domain of your address in
            your domain's own autoconfiguration file, Mozilla Thunderbird's public provider database and DNS. Only the domain is sent, never your
            password or the rest of your address.
          </li>
          <li>
            <strong>Remote images</strong>, only when you click <em>Show images</em> on a message. The image is fetched from the sender's server, which
            can then see your IP address and that the message was opened. Remote content is blocked by default.
          </li>
        </ul>
      </>
    ),
  },
  {
    id: "telemetry",
    title: "Usage ping (the only telemetry)",
    body: (
      <>
        <p>
          At most once an hour, official release builds download a 1-byte file from Freyr's GitHub releases. GitHub's public download counter for
          that file is what powers the "people using Freyr" number on this website. The request carries no account, device or installation
          identifier and no settings or mail data. Freyr keeps a small file named <code>usage-hour</code> on your computer so the same hour is not
          counted twice.
        </p>
        <p>
          You can turn the ping off in <strong>Settings → Privacy</strong>. Development builds and builds you compile yourself never send it. Freyr has
          no analytics, crash reporting or advertising SDKs.
        </p>
      </>
    ),
  },
  {
    id: "website",
    title: "This website",
    body: (
      <>
        <p>This website is a static site hosted on GitHub Pages. It uses no cookies, analytics, advertising or tracking scripts, and fonts are served from the site itself.</p>
        <ul>
          <li>
            To show the star count, latest version, download counts and active-user number, your browser requests public data from{" "}
            <code>api.github.com</code> and <code>raw.githubusercontent.com</code>. Those responses are cached in your browser's session storage for a short time.
          </li>
          <li>Your theme and animation choices are saved in your browser's local storage and never leave your device.</li>
          <li>
            GitHub, as the host, may log technical data such as your IP address. See the{" "}
            <Ext href="https://docs.github.com/site-policy/privacy-policies/github-general-privacy-statement">GitHub General Privacy Statement</Ext>.
          </li>
        </ul>
      </>
    ),
  },
  {
    id: "third-parties",
    title: "Third-party services",
    body: (
      <>
        <p>
          Your mail provider and GitHub process data under their own privacy policies, which we do not control. When Freyr talks to Google,
          Microsoft or another provider, it does so on your behalf with your account; what the provider does with your mail is governed by your
          agreement with them.
        </p>
        <p>We do not sell personal information, and we do not share it for cross-context behavioral advertising, because we never have it.</p>
      </>
    ),
  },
  {
    id: "retention",
    title: "Retention and deletion",
    body: (
      <>
        <p>Because your data stays on your device and with your provider, you are in control of it:</p>
        <ul>
          <li><strong>Remove an account</strong> in Freyr to delete its keychain entry, clear its cached messages and revoke its sign-in grant at Google or Microsoft.</li>
          <li><strong>Uninstall Freyr</strong> and delete the <code>Freyr</code> folder in your configuration directory to remove its settings and account list.</li>
          <li><strong>Revoke access</strong> at any time from your Google or Microsoft account settings (links above).</li>
        </ul>
        <p>The project keeps no copy of your data, so there is nothing for us to delete on our side.</p>
      </>
    ),
  },
  {
    id: "security",
    title: "Security",
    body: (
      <>
        <p>
          Freyr signs in with OAuth 2.0 and PKCE, keeps secrets in the OS keychain, uses TLS for every connection with host names verified, blocks
          remote content by default and installs only updates signed by the project. The full source is public so anyone can check this.
        </p>
        <p>
          No software is perfectly secure. If you find a vulnerability, please report it privately through{" "}
          <Ext href={ADVISORY}>GitHub's private vulnerability reporting</Ext> rather than in a public issue.
        </p>
      </>
    ),
  },
  {
    id: "rights",
    title: "Your rights and children's privacy",
    body: (
      <>
        <p>
          Depending on where you live, laws such as the GDPR or the CCPA give you rights to access, correct, delete or move your personal data. Since
          the project does not collect or hold personal data about you, there is usually nothing for us to provide; the data Freyr uses is on your
          device and with your mail provider, whom you can contact to exercise those rights. You are still welcome to contact us with any question.
        </p>
        <p>Freyr is not directed at children under 13 (or the minimum age in your country), and we do not knowingly collect data from them.</p>
      </>
    ),
  },
  {
    id: "changes",
    title: "Changes to this policy",
    body: (
      <p>
        If the way Freyr handles data changes, we will update this page and the date at the top before the change ships. The full history of this
        policy is public in the project's Git repository. Material changes will also be mentioned in the release notes.
      </p>
    ),
  },
  {
    id: "contact",
    title: "Contact",
    body: (
      <p>
        Questions about this policy can be raised on the <Ext href={ISSUES}>issue tracker</Ext>. For anything private, including security reports,
        use <Ext href={ADVISORY}>private vulnerability reporting</Ext> on GitHub.
      </p>
    ),
  },
];

export function PrivacyPolicy() {
  return (
    <LegalPage
      eyebrow="Legal"
      title="Privacy Policy"
      updated={PRIVACY_UPDATED}
      intro={
        <p>
          Freyr is built so that your mail stays between you and your mail provider. This policy explains what the app and this website access, why,
          and the choices you have. See also the <a href={`${HOME}terms/`}>Terms of Service</a>.
        </p>
      }
      sections={sections}
    />
  );
}
