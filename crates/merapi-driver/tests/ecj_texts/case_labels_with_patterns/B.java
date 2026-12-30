class B {
	int a(Character c) {
		return switch (c) {
			case Character d -> 1;
			case 65 -> 2;
			case (short) 66 -> 3;
		};
	}
}
