from __future__ import annotations


class Cart:
    def __init__(self):
        self.lines = []

    def add(self, cents):
        if cents <= 0:
            raise ValueError("cents must be positive")
        self.lines.append(cents)

    @property
    def total(self):
        return sum(c for c in self.lines if c > 0)

    def load(self, rows):
        for row in rows:
            if row and row[0] > 0 and row[1]:
                self.add(row[0])
            else:
                for extra in row:
                    if extra:
                        self.add(extra)
