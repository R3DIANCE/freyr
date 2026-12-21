import { Ext, HOME, LegalPage, type LegalSection } from "./LegalPage";
import { LICENSE_URL, REPO_URL } from "../config";

const TERMS_UPDATED = "2026-12-21";

const ISSUES = `${REPO_URL}/issues`;

const sections: LegalSection[] = [
  {
    id: "acceptance",
    title: "Agreement to these terms",
    body: (
      <>
        <p>
          These Terms of Service ("Terms") apply to your use of the Freyr desktop app, including official release builds and their built-in Google
          and Microsoft sign-in clients, the extension catalog, automatic updates and this website (together, the "Service"). "Freyr", "we" and "us"
          mean the open-source project and its maintainers.
        </p>
        <p>By downloading, installing or using the Service, you agree to these Terms. If you do not agree, do not use the Service.</p>
      </>
    ),
  },
  {
    id: "license",
    title: "Open-source license",
    body: (
      <>
        <p>
          Freyr's source code is licensed under the <Ext href={LICENSE_URL}>Apache License, Version 2.0</Ext>. Nothing in these Terms limits the
          rights that license gives you to use, copy, modify and distribute the code. If these Terms and the license conflict regarding the source
          code, the license governs.
        </p>
        <p>
          These Terms additionally cover things the license does not: the official binaries we publish, the OAuth clients registered to the
          project, the update and extension services, and this website.
        </p>
        <p>
          Freyr includes third-party components under their own licenses, including the IBM Plex Sans font (SIL Open Font License 1.1), Lucide icons
          (ISC) and provider logos from SVG Logos and Simple Icons (CC0), theSVG (MIT) and selfh.st/icons (CC BY 4.0). Those licenses apply to those
          components.
        </p>
      </>
    ),
  },
  {
    id: "eligibility",
    title: "Eligibility and your accounts",
    body: (
      <>
        <p>You must be old enough to agree to these Terms in your country, and at least 13 years old.</p>
        <p>
          Freyr is a client for mail accounts you already have. You are responsible for the accounts you connect, for keeping your device and its
          credential store secure, and for everything sent from your accounts using Freyr. Only connect accounts you are authorized to use.
        </p>
      </>
    ),
  },
  {
    id: "providers",
    title: "Mail providers and third-party services",
    body: (
      <>
        <p>
          The Service connects to third-party services, including Google (Gmail), Microsoft (Outlook.com, Hotmail and Microsoft 365), Apple (iCloud),
          Yahoo, AOL, Fastmail, Zoho, GMX, mail.com, Yandex, Proton Mail (through Proton Mail Bridge), other IMAP/SMTP providers, GitHub, and, when
          looking up mail servers, Mozilla's Thunderbird provider database and Cloudflare's DNS. Your use of those services is governed by their own terms and policies, such as the{" "}
          <Ext href="https://policies.google.com/terms">Google Terms of Service</Ext> and the{" "}
          <Ext href="https://www.microsoft.com/servicesagreement">Microsoft Services Agreement</Ext>, and you must follow them when using Freyr.
        </p>
        <p>
          We do not control those services and are not responsible for their availability, their handling of your data, or changes they make that
          affect Freyr. A provider may limit, suspend or end the access Freyr relies on at any time.
        </p>
      </>
    ),
  },
  {
    id: "acceptable-use",
    title: "Acceptable use",
    body: (
      <>
        <p>You agree not to use the Service to:</p>
        <ul>
          <li>send spam, bulk unsolicited messages, phishing or malware;</li>
          <li>harass, threaten, defraud or impersonate others;</li>
          <li>break any law, or infringe anyone's intellectual property, privacy or other rights;</li>
          <li>access accounts or data you are not authorized to access;</li>
          <li>
            extract the OAuth client credentials built into official releases to use them in another application, or use them in a way that breaks
            Google's or Microsoft's developer policies;
          </li>
          <li>interfere with, overload or attack GitHub, a mail provider or the project's update and statistics infrastructure.</li>
        </ul>
        <p>
          If you build Freyr from source, please register your own OAuth clients as described in the project's README instead of reusing the
          official ones.
        </p>
      </>
    ),
  },
  {
    id: "updates",
    title: "Updates and extensions",
    body: (
      <>
        <p>
          Official builds check GitHub for new versions shortly after launch and every 6 hours. By default, a new version is downloaded in the
          background, its signature is checked, and it replaces the running app the next time Freyr is hidden in the tray or when you choose{" "}
          <strong>Restart now</strong>. Updates may add, change or remove features. You can turn automatic installs off in{" "}
          <strong>Settings → Updates</strong> and install updates manually instead.
        </p>
        <p>
          Release binaries are signed by the project for the updater but are not yet code-signed with an operating-system certificate, so Windows
          SmartScreen or macOS Gatekeeper may ask you to confirm the first launch. Download Freyr only from the project's GitHub Releases page.
        </p>
        <p>
          Extensions in the catalog are free and ship inside Freyr as part of its code. Installing one does not run code downloaded from the
          internet. Extensions may be added, changed or withdrawn at any time.
        </p>
      </>
    ),
  },
  {
    id: "privacy",
    title: "Privacy",
    body: (
      <p>
        Freyr has no server and does not collect your mail or personal data. The <a href={`${HOME}privacy/`}>Privacy Policy</a> explains exactly
        what the app accesses, how Google and Microsoft user data are handled, and the optional anonymous user count. It is part of these Terms.
      </p>
    ),
  },
  {
    id: "cost",
    title: "Cost and availability",
    body: (
      <p>
        Freyr is free. We may change, suspend or stop any part of the Service, including official builds, the built-in sign-in clients, updates,
        the extension catalog and this website, at any time and without notice. Because the source code is open, you can keep building and running
        Freyr yourself under the license.
      </p>
    ),
  },
  {
    id: "warranty",
    title: "No warranty",
    body: (
      <p className="uppercase text-[13px] tracking-[0.01em]">
        To the fullest extent permitted by law, the Service is provided "as is" and "as available", without warranties or conditions of any kind,
        express or implied, including warranties of merchantability, fitness for a particular purpose, title and non-infringement. We do not
        warrant that the Service will be uninterrupted, secure or error-free, that mail will be delivered, synced or displayed correctly, or that
        data will not be lost. Keep your own backups of important mail.
      </p>
    ),
  },
  {
    id: "liability",
    title: "Limitation of liability",
    body: (
      <>
        <p className="uppercase text-[13px] tracking-[0.01em]">
          To the fullest extent permitted by law, in no event will the Freyr project, its maintainers or contributors be liable for any indirect,
          incidental, special, consequential, exemplary or punitive damages, or for any loss of data, mail, profits, revenue, goodwill or business,
          arising out of or related to the Service or these Terms, however caused and under any theory of liability, even if advised of the
          possibility of such damages. Because the Service is provided free of charge, our total liability for any claim will not exceed zero US
          dollars (US$0) or, where a minimum applies by law, the lowest amount permitted.
        </p>
        <p>Some jurisdictions do not allow certain exclusions or limits, so some of the above may not apply to you. Nothing in these Terms limits rights you have under consumer-protection law that cannot be waived.</p>
      </>
    ),
  },
  {
    id: "indemnity",
    title: "Your responsibility",
    body: (
      <p>
        To the extent permitted by law, you agree to defend and hold harmless the project, its maintainers and contributors from claims, damages and
        expenses arising from your misuse of the Service or your breach of these Terms or of a third party's terms.
      </p>
    ),
  },
  {
    id: "termination",
    title: "Termination",
    body: (
      <p>
        You can stop using the Service at any time by removing your accounts in Freyr and uninstalling it. If you break these Terms, we may block your
        use of the official builds' sign-in clients or other parts of the Service we operate. Sections that by their nature should survive (such as
        No warranty, Limitation of liability and Your responsibility) survive termination.
      </p>
    ),
  },
  {
    id: "trademarks",
    title: "Trademarks",
    body: (
      <p>
        Freyr is an independent project and is not affiliated with, endorsed by or sponsored by Google LLC, Microsoft Corporation, Apple Inc., Zed
        Industries, Inc. or any mail provider. Gmail, Google, Outlook, Microsoft 365, iCloud and other product names and logos are trademarks of
        their respective owners and are used only to identify services. The Apache License does not grant permission to use the Freyr name or logo except to describe the origin of the work.
      </p>
    ),
  },
  {
    id: "changes",
    title: "Changes to these terms",
    body: (
      <p>
        We may update these Terms from time to time. When we do, we will change the date at the top of this page, and the history of every change is
        public in the project's Git repository. Continuing to use the Service after a change takes effect means you accept the updated Terms.
      </p>
    ),
  },
  {
    id: "general",
    title: "General",
    body: (
      <p>
        If any part of these Terms is found unenforceable, the rest stays in effect. Our not enforcing a provision is not a waiver of it. These Terms,
        together with the Privacy Policy and the Apache License 2.0, are the entire agreement between you and the project about the Service.
      </p>
    ),
  },
  {
    id: "contact",
    title: "Contact",
    body: (
      <p>
        Questions about these Terms can be raised on the project's <Ext href={ISSUES}>issue tracker</Ext>.
      </p>
    ),
  },
];

export function TermsOfService() {
  return (
    <LegalPage
      eyebrow="Legal"
      title="Terms of Service"
      updated={TERMS_UPDATED}
      intro={
        <p>
          Freyr is free, open-source software. These terms are short on purpose: they explain the few rules for using the official builds and
          sign-in clients, and that the software comes without a warranty. See also the <a href={`${HOME}privacy/`}>Privacy Policy</a>.
        </p>
      }
      sections={sections}
    />
  );
}
