interface I {
    String foo(String x) throws Exception;
}
public class X {
	static final boolean FALSE = false;
	static final boolean TRUE = true;
	void goo(I i) {
	}
	void zoo() {
		final boolean NIJAM = true;
		final boolean POI = false;
       final boolean BLANK;
       BLANK = true;
		goo((x) -> { while (FALSE) throw new Exception(); });
		goo((x) -> { while (TRUE) throw new Exception(); });
		goo((x) -> { while (NIJAM) throw new Exception(); });
		goo((x) -> { while (POI) throw new Exception(); });
		goo((x) -> { if (TRUE) throw new Exception(); else throw new Exception(); });
		goo((x) -> { if (TRUE) throw new Exception(); });
		goo((x) -> { if (true) throw new Exception(); else throw new Exception(); });
		goo((x) -> { if (false) throw new Exception(); else throw new Exception(); });
		goo((x) -> { while (BLANK) throw new Exception(); });
	}
}
