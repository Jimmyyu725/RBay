#!/bin/sh
# Runs under Debian Installer (BusyBox), after the operator selected a target.
set -eu
umask 077
if [ "$#" -eq 0 ]; then
    test -d /target/var/tmp
    test -f /target/etc/debian_version
    test -r /cdrom/rbay/SHA256SUMS
    command -v in-target >/dev/null
    # Don't run programs directly from the (possibly noexec) install medium.
    dir=$(mktemp -d /target/var/tmp/rbay-install.XXXXXXXX)
    trap 'rm -rf "$dir"' EXIT
    cp /cdrom/rbay/* "$dir/"
    in-target /bin/bash "${dir#/target}/install.sh" stage
    test -x /target/usr/local/sbin/rbayctl
    test -L /target/etc/systemd/system/multi-user.target.wants/rbay-agent.service
    test ! -e /target/etc/rbay/agent.env
    logger -t rbay-installer "RBay installation staged; credentials will be generated at first boot"
    exit 0
fi

# Second half: execute inside the new Debian system, never on a running host.
[ "$1" = stage ] && [ "$#" -eq 1 ] || exit 2
cd "$(dirname "$0")"
case "$PWD" in /var/tmp/rbay-install.????????) ;; *) exit 2 ;; esac
[ "$(id -u)" = 0 ] && [ ! -d /run/systemd/system ] || exit 2
export PATH=/usr/sbin:/usr/bin:/sbin:/bin
sha256sum --check --strict SHA256SUMS
grep -q '^13\.' /etc/debian_version
arch=$(dpkg --print-architecture)
[ "$arch" = "$(cat architecture)" ]
for tool in python3 sshd sudo useradd ip; do command -v "$tool" >/dev/null; done
if getent passwd rbay >/dev/null || getent group rbay >/dev/null; then
    echo 'RBay: reserved account or group rbay already exists; choose another administrator name' >&2
    exit 1
fi
units=/etc/systemd/system
for entry in /opt/rbay /etc/rbay /etc/rbay-image /usr/local/sbin/rbayctl \
    /usr/local/sbin/rbay-debian-update "$units/rbay-init.service" "$units/rbay-agent.service" \
    "$units/multi-user.target.wants/rbay-agent.service"; do
    if [ -e "$entry" ] || [ -L "$entry" ]; then
        echo "RBay: refusing to replace $entry" >&2
        exit 1
    fi
done
# Use the same offline installation logic as the virtual appliance.
sha=$(sha256sum rbay-agent | cut -d' ' -f1)
mkdir stage
RBAY_ROOT="$PWD/stage" /bin/bash ./rbayctl install ./rbay-agent "$sha"
install -d -m 0755 /opt /usr/local/sbin "$units/multi-user.target.wants"
cp -a stage/opt/rbay /opt/
cp -a stage/etc/rbay /etc/
install -m 0755 stage/usr/local/sbin/rbayctl /usr/local/sbin/rbayctl
install -m 0755 debian-update.sh /usr/local/sbin/rbay-debian-update
install -m 0644 stage/etc/systemd/system/rbay-*.service "$units/"
ln -s ../rbay-agent.service "$units/multi-user.target.wants/rbay-agent.service"
printf 'NAME="RBay OS"\nBASE=debian-13\nARCH=%s\nMEDIA=netinst\nAGENT_SHA256=%s\n' \
    "$arch" "$sha" >/etc/rbay-image
chmod 0644 /etc/rbay-image
install -d -m 0755 /etc/issue.d
install -m 0644 rbay.issue /etc/issue.d/70-rbay.issue
systemctl --root=/ enable ssh.service
test -x /opt/rbay/current/rbay-agent
test "$(sha256sum /opt/rbay/current/rbay-agent | cut -d' ' -f1)" = "$sha"
