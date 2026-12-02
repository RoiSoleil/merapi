package p;

import java.util.ArrayList;
import java.util.List;

import lib.AbstractVisitor;
import lib.Node;
import lib.Task;
import lib.Visitor;

public class Main {
	static List<String> collect(Node n) {
		List<String> seen = new ArrayList<>();
		n.visit(new AbstractVisitor<>() {
			@Override
			public void meet(String node) {
				seen.add(node);
			}
		});
		n.visit(new lib.AbstractVisitor<>() {
			@Override
			public void meet(String node) {
				seen.add(node.toUpperCase());
			}
		});
		return seen;
	}

	static void direct(Node n) {
		n.visit(new Visitor<>() {
			@Override
			public void meet(String node) {
			}
		});
	}

	static void task() {
		var t = new Task<>();
		t.run();
		Task<?> u = new Task<>();
		u.hashCode();
	}
}
