"""One read-only INBOX snapshot. Input contains a password path, never a password."""
import email.policy
import imaplib
import json
import re
import ssl
import sys
from email.parser import BytesHeaderParser, BytesParser
from html.parser import HTMLParser
from pathlib import Path
from urllib.parse import parse_qsl, quote, urlsplit


def checked(result):
    status, data = result
    if status != 'OK':
        raise ValueError('IMAP request failed')
    return data


def label(value):
    return ' '.join(''.join(c if c.isprintable() else ' ' for c in str(value)).split())[:160]


def unsubscribe_target(value):
    if not value or any(c.isspace() or not c.isprintable() for c in value):
        return None
    try:
        url = urlsplit(value)
        if url.scheme in ('https', 'http') and url.hostname and not url.username:
            return value
        if (url.scheme == 'mailto' and '@' in url.path and not url.netloc
                and all(key.lower() in ('subject', 'body') for key, _ in
                        parse_qsl(url.query, keep_blank_values=True, strict_parsing=True))):
            return value
    except ValueError:
        pass
    return None


class UnsubscribeLinks(HTMLParser):
    def __init__(self):
        super().__init__()
        self.href = self.result = None
        self.text = []

    def handle_starttag(self, tag, attrs):
        if tag == 'a':
            self.href = unsubscribe_target(dict(attrs).get('href'))
            self.text = []

    def handle_data(self, data):
        if self.href:
            self.text.append(data)

    def handle_endtag(self, tag):
        if tag == 'a' and self.href:
            if not self.result and 'unsubscribe' in (self.href + ' ' + ''.join(self.text)).lower():
                self.result = self.href
            self.href = None


def body_target(message):
    for kind in ('html', 'plain'):
        part = message.get_body(preferencelist=(kind,))
        if not part:
            continue
        text = part.get_content()
        if kind == 'html':
            links = UnsubscribeLinks()
            links.feed(text)
            links.close()
            if links.result:
                return links.result
        else:
            for match in re.finditer(r'(?:https?://|mailto:)[^\s<>"]+', text, re.I):
                prefix = text[max(0, match.start() - 80):match.start()]
                value = match.group().rstrip('.,;)')
                if ('unsubscribe' in value.lower() or
                    re.search(r'\bunsubscribe(?:\s+(?:here|at|link))?\s*[:<\-]?\s*$', prefix, re.I)):
                    if target := unsubscribe_target(value):
                        return target
    return None


def find_unsubscribe(mailbox, uid):
    def fetch_literal(field):
        records = checked(mailbox.uid('fetch', str(uid), f'({field})'))
        return next(record[1] for record in records if isinstance(record, tuple))

    headers = fetch_literal('BODY.PEEK[HEADER.FIELDS (LIST-UNSUBSCRIBE)]')
    header = BytesHeaderParser(policy=email.policy.default).parsebytes(headers)
    for value in re.findall(r'<([^<>]+)>', str(header.get('List-Unsubscribe', ''))):
        if target := unsubscribe_target(value.strip()):
            return target
    limit = 2 * 1024 * 1024
    raw = fetch_literal(f'BODY.PEEK[]<0.{limit + 1}>')
    if len(raw) <= limit:
        return body_target(BytesParser(policy=email.policy.default).parsebytes(raw))
    return None


def snapshot(account, selection=None):
    with imaplib.IMAP4_SSL(account['server'], port=account['port'], timeout=20,
                           ssl_context=ssl.create_default_context()) as mailbox:
        password = Path(account['passwordFile']).read_text().rstrip('\r\n')
        mailbox.login(account['user'], password)
        checked(mailbox.select('INBOX', readonly=True))
        validity = int(mailbox.response('UIDVALIDITY')[1][0])
        if selection:
            expected, uid = selection
            if validity != expected:
                raise ValueError('Inbox changed')
            return find_unsubscribe(mailbox, uid)
        uids = list(map(int, checked(mailbox.uid('search', None, 'UNSEEN'))[0].split()))
        messages = []
        if uids:
            # Gmail advertises its thread-ID extension after authentication.
            capabilities = b' '.join(checked(mailbox.capability())).upper().split()
            gmail = b'X-GM-EXT-1' in capabilities
            fields = 'UID BODY.PEEK[HEADER.FIELDS (FROM REPLY-TO SUBJECT)]'
            if gmail:
                fields += ' X-GM-THRID'
            newest = sorted(uids, reverse=True)[:30]
            records = checked(mailbox.uid('fetch', ','.join(map(str, newest)), f'({fields})'))
            for index, record in enumerate(records):
                if not isinstance(record, tuple):
                    continue
                # The IMAP server may return UID / thread ID after the header literal.
                meta, raw = record
                if index + 1 < len(records) and isinstance(records[index + 1], bytes):
                    meta += b' ' + records[index + 1]
                uid = int(re.search(rb'\bUID (\d+)', meta)[1])
                if gmail:
                    thread = int(re.search(rb'X-GM-THRID (\d+)', meta)[1])
                    url = f"https://mail.google.com/mail/?authuser={quote(account['user'], safe='')}#all/{thread:x}"
                else:
                    url = (account.get('messageUrl') or account['webmailUrl']).replace('{uid}', str(uid))
                header = BytesHeaderParser(policy=email.policy.default).parsebytes(raw)
                sender = label(header.get('From', 'Unknown sender'))
                subject = label(header.get('Subject', '')) or '(no subject)'
                reply_header = header.get('Reply-To') or header.get('From')
                addresses = getattr(reply_header, 'addresses', ())
                reply = None
                if addresses and addresses[0].domain:
                    reply = 'mailto:' + quote(addresses[0].addr_spec, safe='@')
                    reply += '?subject=' + quote(subject if subject.lower().startswith('re:') else 'Re: ' + subject)
                messages.append(dict(uid=uid, label=f'{sender} — {subject}', url=url, reply=reply))
        return dict(validity=validity, count=len(uids), newest=max(uids, default=0),
                    messages=sorted(messages, key=lambda item: -item['uid']))


if __name__ == '__main__':
    try:
        print(json.dumps(snapshot(json.load(sys.stdin), list(map(int, sys.argv[1:])))))
    except Exception as error:
        # Authentication replies can contain provider-specific sensitive details.
        sys.exit(f'Mail check failed ({type(error).__name__})')
