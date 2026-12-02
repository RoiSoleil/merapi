package lib;

public interface Visitor<X extends Exception> {
	void meet(String node) throws X;
}
