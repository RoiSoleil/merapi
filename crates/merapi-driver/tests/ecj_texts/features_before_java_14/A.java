class A {
	int m(int i) {
		switch (i) {
			case 1, 2, 3: break;
			case 4 : break;
		}
		switch (i) {
			case 1, 2 -> i++;
			default -> i--;
		}
		return switch (i) { default -> 1; };
	}
	String s = """
		a""";
	boolean n(Object o, java.util.List<?> l, Integer j) {
		return o instanceof String s || l instanceof java.util.ArrayList<? extends Number>;
	}
}
