---- MODULE RelaySlots_TTrace_1798200402 ----
EXTENDS Sequences, TLCExt, RelaySlots, Toolbox, Naturals, TLC

_expression ==
    LET RelaySlots_TEExpression == INSTANCE RelaySlots_TEExpression
    IN RelaySlots_TEExpression!expression
----

_trace ==
    LET RelaySlots_TETrace == INSTANCE RelaySlots_TETrace
    IN RelaySlots_TETrace!trace
----

_inv ==
    ~(
        TLCGet("level") = Len(_TETrace)
        /\
        bHi = (99999)
        /\
        bStart = (99999)
        /\
        bLo = (99999)
        /\
        cHi = (99999)
        /\
        cLo = (99999)
        /\
        cStart = (12)
        /\
        exchanges = (0)
        /\
        aStart = (13)
        /\
        aNext = (26)
        /\
        xid = (0)
        /\
        bEnd = (99999)
        /\
        cEnd = (14)
        /\
        aEnd = (14)
        /\
        now = (13)
        /\
        cFrom = ("B")
        /\
        bXid = (1)
        /\
        cLen = (2)
        /\
        inbox = ({})
        /\
        cXid = (1)
    )
----

_init ==
    /\ aEnd = _TETrace[1].aEnd
    /\ cLo = _TETrace[1].cLo
    /\ now = _TETrace[1].now
    /\ bHi = _TETrace[1].bHi
    /\ cStart = _TETrace[1].cStart
    /\ xid = _TETrace[1].xid
    /\ cHi = _TETrace[1].cHi
    /\ bStart = _TETrace[1].bStart
    /\ aNext = _TETrace[1].aNext
    /\ inbox = _TETrace[1].inbox
    /\ aStart = _TETrace[1].aStart
    /\ exchanges = _TETrace[1].exchanges
    /\ cXid = _TETrace[1].cXid
    /\ bXid = _TETrace[1].bXid
    /\ cLen = _TETrace[1].cLen
    /\ cEnd = _TETrace[1].cEnd
    /\ bEnd = _TETrace[1].bEnd
    /\ bLo = _TETrace[1].bLo
    /\ cFrom = _TETrace[1].cFrom
----

_next ==
    /\ \E i,j \in DOMAIN _TETrace:
        /\ \/ /\ j = i + 1
              /\ i = TLCGet("level")
        /\ aEnd  = _TETrace[i].aEnd
        /\ aEnd' = _TETrace[j].aEnd
        /\ cLo  = _TETrace[i].cLo
        /\ cLo' = _TETrace[j].cLo
        /\ now  = _TETrace[i].now
        /\ now' = _TETrace[j].now
        /\ bHi  = _TETrace[i].bHi
        /\ bHi' = _TETrace[j].bHi
        /\ cStart  = _TETrace[i].cStart
        /\ cStart' = _TETrace[j].cStart
        /\ xid  = _TETrace[i].xid
        /\ xid' = _TETrace[j].xid
        /\ cHi  = _TETrace[i].cHi
        /\ cHi' = _TETrace[j].cHi
        /\ bStart  = _TETrace[i].bStart
        /\ bStart' = _TETrace[j].bStart
        /\ aNext  = _TETrace[i].aNext
        /\ aNext' = _TETrace[j].aNext
        /\ inbox  = _TETrace[i].inbox
        /\ inbox' = _TETrace[j].inbox
        /\ aStart  = _TETrace[i].aStart
        /\ aStart' = _TETrace[j].aStart
        /\ exchanges  = _TETrace[i].exchanges
        /\ exchanges' = _TETrace[j].exchanges
        /\ cXid  = _TETrace[i].cXid
        /\ cXid' = _TETrace[j].cXid
        /\ bXid  = _TETrace[i].bXid
        /\ bXid' = _TETrace[j].bXid
        /\ cLen  = _TETrace[i].cLen
        /\ cLen' = _TETrace[j].cLen
        /\ cEnd  = _TETrace[i].cEnd
        /\ cEnd' = _TETrace[j].cEnd
        /\ bEnd  = _TETrace[i].bEnd
        /\ bEnd' = _TETrace[j].bEnd
        /\ bLo  = _TETrace[i].bLo
        /\ bLo' = _TETrace[j].bLo
        /\ cFrom  = _TETrace[i].cFrom
        /\ cFrom' = _TETrace[j].cFrom

\* Uncomment the ASSUME below to write the states of the error trace
\* to the given file in Json format. Note that you can pass any tuple
\* to `JsonSerialize`. For example, a sub-sequence of _TETrace.
    \* ASSUME
    \*     LET J == INSTANCE Json
    \*         IN J!JsonSerialize("RelaySlots_TTrace_1798200402.json", _TETrace)

=============================================================================

 Note that you can extract this module `RelaySlots_TEExpression`
  to a dedicated file to reuse `expression` (the module in the 
  dedicated `RelaySlots_TEExpression.tla` file takes precedence 
  over the module `RelaySlots_TEExpression` below).

---- MODULE RelaySlots_TEExpression ----
EXTENDS Sequences, TLCExt, RelaySlots, Toolbox, Naturals, TLC

expression == 
    [
        \* To hide variables of the `RelaySlots` spec from the error trace,
        \* remove the variables below.  The trace will be written in the order
        \* of the fields of this record.
        aEnd |-> aEnd
        ,cLo |-> cLo
        ,now |-> now
        ,bHi |-> bHi
        ,cStart |-> cStart
        ,xid |-> xid
        ,cHi |-> cHi
        ,bStart |-> bStart
        ,aNext |-> aNext
        ,inbox |-> inbox
        ,aStart |-> aStart
        ,exchanges |-> exchanges
        ,cXid |-> cXid
        ,bXid |-> bXid
        ,cLen |-> cLen
        ,cEnd |-> cEnd
        ,bEnd |-> bEnd
        ,bLo |-> bLo
        ,cFrom |-> cFrom
        
        \* Put additional constant-, state-, and action-level expressions here:
        \* ,_stateNumber |-> _TEPosition
        \* ,_aEndUnchanged |-> aEnd = aEnd'
        
        \* Format the `aEnd` variable as Json value.
        \* ,_aEndJson |->
        \*     LET J == INSTANCE Json
        \*     IN J!ToJson(aEnd)
        
        \* Lastly, you may build expressions over arbitrary sets of states by
        \* leveraging the _TETrace operator.  For example, this is how to
        \* count the number of times a spec variable changed up to the current
        \* state in the trace.
        \* ,_aEndModCount |->
        \*     LET F[s \in DOMAIN _TETrace] ==
        \*         IF s = 1 THEN 0
        \*         ELSE IF _TETrace[s].aEnd # _TETrace[s-1].aEnd
        \*             THEN 1 + F[s-1] ELSE F[s-1]
        \*     IN F[_TEPosition - 1]
    ]

=============================================================================



Parsing and semantic processing can take forever if the trace below is long.
 In this case, it is advised to uncomment the module below to deserialize the
 trace from a generated binary file.

\*
\*---- MODULE RelaySlots_TETrace ----
\*EXTENDS IOUtils, RelaySlots, TLC
\*
\*trace == IODeserialize("RelaySlots_TTrace_1798200402.bin", TRUE)
\*
\*=============================================================================
\*

---- MODULE RelaySlots_TETrace ----
EXTENDS RelaySlots, TLC

trace == 
    <<
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 0,xid |-> 0,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 0,cFrom |-> "A",bXid |-> 0,cLen |-> 0,inbox |-> {},cXid |-> 0]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 0,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 1,now |-> 0,cFrom |-> "A",bXid |-> 0,cLen |-> 0,inbox |-> {},cXid |-> 0]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 0,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 1,now |-> 1,cFrom |-> "A",bXid |-> 0,cLen |-> 0,inbox |-> {},cXid |-> 0]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 1,cFrom |-> "A",bXid |-> 0,cLen |-> 0,inbox |-> {[xid |-> 1, to |-> "C", from |-> "A", end |-> 1, len |-> 1, at |-> 1]},cXid |-> 0]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 4,cLo |-> 2,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 1,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 4,cLo |-> 2,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 2,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 4,cLo |-> 2,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 3,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 4,cLo |-> 2,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 4,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 4,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 5,aEnd |-> 99999,now |-> 4,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 4,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 5,aEnd |-> 99999,now |-> 5,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 5,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {[xid |-> 1, to |-> "B", from |-> "A", end |-> 5, len |-> 1, at |-> 7]},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 6,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {[xid |-> 1, to |-> "B", from |-> "A", end |-> 5, len |-> 1, at |-> 7]},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 7,cFrom |-> "A",bXid |-> 0,cLen |-> 1,inbox |-> {[xid |-> 1, to |-> "B", from |-> "A", end |-> 5, len |-> 1, at |-> 7]},cXid |-> 1]),
    ([bHi |-> 7,bStart |-> 99999,bLo |-> 7,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 7,cFrom |-> "A",bXid |-> 1,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 7,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 9,cEnd |-> 99999,aEnd |-> 99999,now |-> 7,cFrom |-> "A",bXid |-> 1,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 7,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 9,cEnd |-> 99999,aEnd |-> 99999,now |-> 8,cFrom |-> "A",bXid |-> 1,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 7,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 9,cEnd |-> 99999,aEnd |-> 99999,now |-> 9,cFrom |-> "A",bXid |-> 1,cLen |-> 1,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 9,cFrom |-> "A",bXid |-> 1,cLen |-> 1,inbox |-> {[xid |-> 1, to |-> "C", from |-> "B", end |-> 9, len |-> 2, at |-> 9]},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 12,cLo |-> 10,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 9,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 12,cLo |-> 10,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 10,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 12,cLo |-> 10,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 11,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 12,cLo |-> 10,cStart |-> 99999,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 99999,aEnd |-> 99999,now |-> 12,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 12,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 14,aEnd |-> 99999,now |-> 12,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 12,exchanges |-> 0,aStart |-> 99999,aNext |-> 13,xid |-> 1,bEnd |-> 99999,cEnd |-> 14,aEnd |-> 99999,now |-> 13,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1]),
    ([bHi |-> 99999,bStart |-> 99999,bLo |-> 99999,cHi |-> 99999,cLo |-> 99999,cStart |-> 12,exchanges |-> 0,aStart |-> 13,aNext |-> 26,xid |-> 0,bEnd |-> 99999,cEnd |-> 14,aEnd |-> 14,now |-> 13,cFrom |-> "B",bXid |-> 1,cLen |-> 2,inbox |-> {},cXid |-> 1])
    >>
----


=============================================================================

---- CONFIG RelaySlots_TTrace_1798200402 ----
CONSTANTS
    Horizon = 34
    MLen = 2
    SLen = 2
    Gap = 1
    LMax = 2
    Slack = 1
    CLate = 2
    WaitSlack = 1

INVARIANT
    _inv

CHECK_DEADLOCK
    \* CHECK_DEADLOCK off because of PROPERTY or INVARIANT above.
    FALSE

INIT
    _init

NEXT
    _next

CONSTANT
    _TETrace <- _trace

ALIAS
    _expression
=============================================================================
\* Generated on Fri Dec 25 12:06:42 UTC 2026