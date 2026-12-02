package p;

import java.util.ArrayList;
import java.util.List;

import lib.AbstractVisitor;
import lib.Node;
import lib.Task;

public class Main {
	static List<String> collect(Node n) {
		List<String> seen = new ArrayList<>();
		n.visit(new AbstractVisitor<>() {
			@Override
			public void meet(String node) {
				seen.add(node);
			}
		});
		return seen;
	}

	static void task() {
		var t = new Task<>();
		t.run();
	}
}
