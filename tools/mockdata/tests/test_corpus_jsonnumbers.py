from mockdata.corpus import write_corpus
from mockdata.corpus.jsonnumbers import BIG_DIGITS, DEPTHS, INVALID, NUMBERS, forms

NAMED = len(NUMBERS) * len(forms("1")) + 3 * len(DEPTHS) * 4 + len(INVALID) * 5 + 4


def test_the_named_cases_hold_the_largest_number_and_the_deepest_nesting(tmp_path):
    write_corpus("jsonnumbers", 1, NAMED, tmp_path)
    big = (tmp_path / "big_wmember.json").read_text()
    assert "1" + "0" * BIG_DIGITS in big
    assert '{"k":' * 64 in (tmp_path / "depth_member_d64_n20.json").read_text()
