package lib;

public abstract class AbstractVisitor<X extends Exception> implements Visitor<X> {
	public void meet(String node) throws X {
	}
}
