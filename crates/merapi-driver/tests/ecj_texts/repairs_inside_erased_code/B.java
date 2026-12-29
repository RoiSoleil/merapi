class B {
	static String call(String s) {
		return s;
	+

	static String kind(Object o) {
		return "object";
	}

	static String inLambda(boolean b) {
		return kind(b);
	}

	static String all(int n) {
		String a = switch (n) { case 1 -> ""; default -> "a"; };
		return a + " " } " " + a;
	}

	public static void main(String[] args) {
		System.out.println(inLambda(true));
		System.out.println(all(2));
	}
}
