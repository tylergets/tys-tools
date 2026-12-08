"""One read-only INBOX snapshot. Input contains a password path, never a password."""
import email.policy
import imaplib
import json
import re
import ssl
import sys
from email.parser import BytesHeaderParser
from pathlib import Path
from urllib.parse import quote


def checked(result):
    status, data = result
    if status != 'OK':
        raise ValueError('IMAP request failed')
    return data


def label(value):
    return ' '.join(''.join(c if c.isprintable() else ' ' for c in str(value)).split())[:160]


def snapshot(account):
    with imaplib.IMAP4_SSL(account['server'], port=account['port'], timeout=20,
                           ssl_context=ssl.create_default_context()) as mailbox:
        password = Path(account['passwordFile']).read_text().rstrip('\r\n')
        mailbox.login(account['user'], password)
        checked(mailbox.select('INBOX', readonly=True))
        validity = int(mailbox.response('UIDVALIDITY')[1][0])
        uids = list(map(int, checked(mailbox.uid('search', None, 'UNSEEN'))[0].split()))
        messages = []
        if uids:
            # Gmail advertises its thread-ID extension after authentication.
            capabilities = b' '.join(checked(mailbox.capability())).upper().split()
            gmail = b'X-GM-EXT-1' in capabilities
            fields = 'UID BODY.PEEK[HEADER.FIELDS (FROM SUBJECT)]'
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
                messages.append(dict(uid=uid, label=f'{sender} — {subject}', url=url))
        return dict(validity=validity, count=len(uids), newest=max(uids, default=0),
                    messages=sorted(messages, key=lambda item: -item['uid']))


if __name__ == '__main__':
    try:
        print(json.dumps(snapshot(json.load(sys.stdin))))
    except Exception as error:
        # Authentication replies can contain provider-specific sensitive details.
        sys.exit(f'Mail check failed ({type(error).__name__})')
