package p;

import static p.Star.*;
import static p.Ambiguous.*;
import static p.Star.*;

class Main {
    {
        y();
    }
}

class Ambiguous {
    static void y() {
    }
}

class Base {
    static void y() {
    }
}

class Star extends Base {
}
