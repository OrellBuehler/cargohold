#!/usr/bin/env -S python3 -B
import unittest

from pass_lists import find_problems


class FindProblems(unittest.TestCase):
    def test_growing_and_moving(self):
        self.assertEqual(find_problems({"a.txt": ["x > 1"]}, {"a.txt": ["x > 1", "x > 2"]}), [])
        self.assertEqual(find_problems({"a.txt": ["x > 1"]}, {"b.txt": ["x > 1"]}), [])

    def test_losing(self):
        self.assertEqual(len(find_problems({"a.txt": ["x > 1"]}, {"a.txt": []})), 1)
        self.assertEqual(len(find_problems({"a.txt": ["x > 1"]}, {})), 1)
        self.assertEqual(len(find_problems({"a.txt": ["x > 1"]}, {"a.txt": ["# x > 1"]})), 1)
        self.assertEqual(find_problems({"a.txt": ["x > 1"]}, {"a.txt": ["# x > 1: the test is wrong"]}), [])

    def test_databases_do_not_mix(self):
        before = {"sqlite.txt": ["# database: sqlite", "x > 1"]}
        self.assertEqual(len(find_problems(before, {"a.txt": ["x > 1"]})), 1)

    def test_order(self):
        self.assertEqual(len(find_problems({}, {"a.txt": ["b", "a"]})), 1)
        self.assertEqual(len(find_problems({}, {"a.txt": ["a", "a"]})), 1)


if __name__ == "__main__":
    unittest.main()
