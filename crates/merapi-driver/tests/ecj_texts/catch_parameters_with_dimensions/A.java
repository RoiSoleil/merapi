class A {
	void a() {
		try { }
		catch (Exception e[]) { }
		catch (RuntimeException[] e) { }
		catch (java.io.IOException[] e[][]) { Missing b; }
		catch (Error | Exception e[]) { }
		catch (ClassCastException[] | IllegalStateException e) { }
	}
}
