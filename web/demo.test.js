'use strict';
const test = require('node:test');
const assert = require('node:assert/strict');
const { createDemo } = require('./demo.js');

const base = () =>
  createDemo({
    milestones: [
      { title: 'Design mockups', amount: 30 },
      { title: 'Final delivery', amount: 70 },
    ],
    deadlineDays: 14,
    startBalance: 1000,
    now: 1700000000000,
  });

test('full lifecycle: deposit, release all, balances settle', () => {
  const d = base();
  d.deposit();
  assert.deepEqual(d.state.balances, { client: 900, contract: 100, freelancer: 0 });
  assert.equal(d.locked(), 100);
  d.release(0);
  assert.equal(d.locked(), 70);
  d.releaseNext();
  assert.deepEqual(d.state.balances, { client: 900, contract: 0, freelancer: 100 });
  assert.equal(d.state.phase, 'closed');
});

test('refund only after deadline, returns unreleased remainder', () => {
  const d = base();
  d.deposit();
  d.release(0);
  assert.throws(() => d.refund(), /DeadlineNotReached/);
  d.advancePastDeadline();
  assert.equal(d.refund(), 70);
  assert.deepEqual(d.state.balances, { client: 970, contract: 0, freelancer: 30 });
  assert.throws(() => d.refund(), /AlreadyRefunded/);
  assert.throws(() => d.release(1), /NotFunded/);
});

test('mutual cancel returns remainder immediately, closes escrow', () => {
  const d = base();
  d.deposit();
  d.release(0);
  assert.equal(d.cancel(), 70);
  assert.equal(d.state.cancelled, true);
  assert.equal(d.locked(), 0);
  assert.throws(() => d.deposit(), /AlreadyRefunded/);
  assert.throws(() => d.cancel(), /AlreadyRefunded/);
});

test('guards mirror contract errors', () => {
  assert.throws(() => createDemo({ milestones: [] }), /InvalidMilestones/);
  assert.throws(
    () => createDemo({ milestones: [{ title: 'X', amount: 0 }] }),
    /InvalidMilestones/
  );
  assert.throws(
    () => createDemo({ milestones: [{ title: 'X', amount: 1 }], deadlineDays: 0 }),
    /InvalidDeadline/
  );
  const d = base();
  assert.throws(() => d.release(0), /NotFunded/);
  assert.throws(() => d.refund(), /NotFunded/);
  d.deposit();
  assert.throws(() => d.deposit(), /AlreadyFunded/);
  assert.throws(() => d.release(9), /MilestoneIndexOutOfRange/);
  d.release(0);
  assert.throws(() => d.release(0), /MilestoneAlreadyReleased/);
});
