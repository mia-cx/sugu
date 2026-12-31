Write a Sugu script named `main.sg` and give the exact command to run it in the current folder.

Check which messages still need a Dutch translation. Read `en.txt` and `nl.txt` from the current folder. Each nonempty line is a unique key, an equals sign, then the message. Messages can contain more equals signs. A missing key or an empty Dutch message needs work. Ignore extra Dutch keys and blank lines.

Print the keys that need work, one per line in English file order. Exit 1 if any need work, 0 otherwise. If either file can't be read, exit 2. Grant only read access to this folder.
