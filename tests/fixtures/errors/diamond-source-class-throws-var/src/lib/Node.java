package lib;

public interface Node {
	<X extends Exception> void visit(Visitor<X> visitor) throws X;
}
